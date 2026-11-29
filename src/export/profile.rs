//! A private, resolved export view for the render profiles. The caller's tree
//! and the resolved original stay untouched.

use crate::api::{Entry, Range};
use crate::options::Profile;
use crate::tables::{PROFILES, ProfileRow};
use serde_json::{Value, json};
use std::collections::HashMap;

use super::common::{children, list, sv, ty};

#[derive(Clone, Copy)]
enum Axis {
    Block,
    Inline,
    Member,
}

struct Filter<'a> {
    row: &'static ProfileRow,
    xrefs: &'a HashMap<String, String>,
    diagnostics: Vec<Entry>,
}

pub fn apply(
    document: &Value,
    profile: Profile,
    xrefs: &HashMap<String, String>,
) -> (Option<Value>, Vec<Entry>) {
    if profile == Profile::Full {
        return (None, Vec::new());
    }
    let row = PROFILES
        .iter()
        .find(|row| row.name == profile.name())
        .unwrap();
    let mut filter = Filter {
        row,
        xrefs,
        diagnostics: Vec::new(),
    };
    let view = filter.node(document, "", 0);
    (Some(view), filter.diagnostics)
}

impl Filter<'_> {
    fn node(&mut self, node: &Value, path: &str, depth: usize) -> Value {
        let Some(fields) = node.as_object() else {
            return node.clone();
        };
        let mut view = serde_json::Map::new();
        for (key, value) in fields {
            if matches!(key.as_str(), "pos" | "attrs") {
                view.insert(key.clone(), value.clone());
                continue;
            }
            let at = format!("{path}/{key}");
            let next = match value {
                Value::Array(items) if items.first().is_some_and(Value::is_object) => {
                    let axis = axis(node, key, items);
                    let level = depth + usize::from(is_container(node));
                    Value::Array(self.nodes(items, &at, level, axis))
                }
                Value::Object(_) if value.get("type").is_some() => self.node(value, &at, depth),
                _ => value.clone(),
            };
            view.insert(key.clone(), next);
        }
        Value::Object(view)
    }

    fn nodes(&mut self, nodes: &[Value], path: &str, depth: usize, axis: Axis) -> Vec<Value> {
        let mut out = Vec::with_capacity(nodes.len());
        for (index, node) in nodes.iter().enumerate() {
            let at = format!("{path}/{index}");
            let block = matches!(axis, Axis::Block);
            if matches!(axis, Axis::Member) || is_structural(ty(node)) {
                out.push(self.node(node, &at, depth));
                continue;
            }
            if is_unwritten(ty(node)) {
                if self.outside(node, block, depth) && ty(node) != "abbreviation_def" {
                    self.report(node, &at, block, depth);
                }
                out.push(node.clone());
                continue;
            }
            if self.outside(node, block, depth) {
                self.report(node, &at, block, depth);
                if block {
                    out.extend(self.degraded_blocks(node));
                } else if let Some(inline) = self.degraded_inline(node) {
                    out.push(inline);
                }
            } else {
                out.push(self.node(node, &at, depth));
            }
        }
        out
    }

    fn outside(&self, node: &Value, block: bool, depth: usize) -> bool {
        let kind = if block
            && matches!(ty(node), "paragraph" | "code_block" | "block_quote")
            && node.get("caption").is_some()
        {
            "figure"
        } else {
            ty(node)
        };
        let (denied, allowed) = if block {
            (self.row.denied_block, self.row.allowed_block)
        } else {
            (self.row.denied_inline, self.row.allowed_inline)
        };
        denied.contains(&kind)
            || allowed.is_some_and(|names| !names.contains(&kind))
            || self
                .row
                .max_nesting
                .is_some_and(|bound| depth + usize::from(is_container(node)) > bound)
    }

    fn report(&mut self, node: &Value, path: &str, block: bool, depth: usize) {
        let kind = ty(node);
        let allowed = if block {
            self.row.allowed_block
        } else {
            self.row.allowed_inline
        };
        let denied = if block {
            self.row.denied_block
        } else {
            self.row.denied_inline
        };
        let message = if denied.contains(&kind) || allowed.is_some_and(|a| !a.contains(&kind)) {
            format!(
                "Degraded a construct the profile \"{}\" does not allow: {kind}.",
                self.row.name
            )
        } else {
            format!(
                "Degraded {kind} because it exceeds the nesting limit of profile \"{}\" at depth {depth}.",
                self.row.name
            )
        };
        let range = node.get("pos").and_then(|pos| {
            Some(Range {
                start_offset: usize::try_from(pos.get("startOffset")?.as_u64()?).ok()?,
                end_offset: usize::try_from(pos.get("endOffset")?.as_u64()?).ok()?,
            })
        });
        self.diagnostics.push(Entry {
            code: "profile-construct-degraded".into(),
            severity: "warning".into(),
            channel: "render-loss".into(),
            message,
            path: Some(path.into()),
            range,
            file: None,
            foreign_type: None,
            included_by: Vec::new(),
        });
    }

    fn degraded_inline(&self, node: &Value) -> Option<Value> {
        let text = self.inline_text(node);
        (!text.is_empty()).then(|| json!({ "type": "text", "value": text }))
    }

    fn inline_text(&self, node: &Value) -> String {
        match ty(node) {
            "image" => format!("[img: {}]", sv(node, "alt").unwrap_or("")),
            "comment" | "critic_comment" => String::new(),
            "text" | "literal_inline" | "code" | "math" | "raw_inline" => {
                sv(node, "value").unwrap_or("").into()
            }
            "smart_punctuation" => sv(node, "glyph")
                .or_else(|| sv(node, "source"))
                .unwrap_or("")
                .into(),
            "symbol" => format!(":{}:", sv(node, "name").unwrap_or("")),
            "xref" => sv(node, "href")
                .and_then(|href| self.xrefs.get(href.trim_start_matches('#')))
                .cloned()
                .unwrap_or_else(|| format!("</#{}>", sv(node, "key").unwrap_or(""))),
            "mention" => format!("@{}", sv(node, "target").unwrap_or("")),
            "tag" => format!("#{}", sv(node, "name").unwrap_or("")),
            "footnote_ref" => format!("[^{}]", sv(node, "key").unwrap_or("")),
            "soft_break" | "hard_break" => "\n".into(),
            "abbreviation" => sv(node, "key").unwrap_or("").into(),
            "inline_extension" if sv(node, "name").is_some_and(|name| name.contains('.')) => self
                .inlines(
                    node.get("fallback")
                        .and_then(Value::as_array)
                        .map_or_else(|| children(node), Vec::as_slice),
                ),
            _ => self.inlines(children(node)),
        }
    }

    fn inlines(&self, nodes: &[Value]) -> String {
        nodes.iter().map(|node| self.inline_text(node)).collect()
    }

    fn degraded_blocks(&self, node: &Value) -> Vec<Value> {
        let text = match ty(node) {
            "heading" => format!(
                "{} {}",
                "#".repeat(node.get("level").and_then(Value::as_u64).unwrap_or(1) as usize),
                self.inlines(children(node))
            ),
            "block_quote" => format!("> {}", self.block_text(children(node))),
            "list" => children(node)
                .iter()
                .map(|item| format!("- {}", self.block_text(children(item))))
                .collect::<Vec<_>>()
                .join(" "),
            "thematic_break" => "---".into(),
            "code_block" | "raw_block" => sv(node, "value")
                .unwrap_or("")
                .trim_end_matches('\n')
                .into(),
            "paragraph" | "line" | "definition_term" => self.inlines(children(node)),
            "div" | "admonition" | "directive" => {
                let title = self.inlines(list(node, "title"));
                [title, self.block_text(children(node))]
                    .into_iter()
                    .filter(|text| !text.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
            }
            "include" => crate::write::include_spelling(node),
            "table" => return self.degraded_table(node),
            _ => {
                return children(node)
                    .iter()
                    .flat_map(|child| self.degraded_blocks(child))
                    .collect();
            }
        };
        self.paragraph(text)
    }

    fn degraded_table(&self, node: &Value) -> Vec<Value> {
        let mut rows = Vec::new();
        for group in children(node) {
            for row in children(group) {
                if ty(row) != "table_row" {
                    continue;
                }
                let line = children(row)
                    .iter()
                    .filter(|cell| cell.get("span").is_none())
                    .map(|cell| self.block_text(children(cell)))
                    .collect::<Vec<_>>()
                    .join(" | ");
                rows.push(line);
            }
        }
        self.paragraph(rows.join("\n"))
    }

    fn block_text(&self, nodes: &[Value]) -> String {
        nodes
            .iter()
            .flat_map(|node| self.degraded_blocks(node))
            .map(|paragraph| self.inlines(children(&paragraph)))
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn paragraph(&self, text: String) -> Vec<Value> {
        if text.is_empty() {
            Vec::new()
        } else {
            vec![json!({ "type": "paragraph", "children": [{ "type": "text", "value": text }] })]
        }
    }
}

fn axis(parent: &Value, key: &str, items: &[Value]) -> Axis {
    if key == "children" {
        return match ty(parent) {
            "paragraph" | "heading" | "definition_term" | "line" | "caption_number"
            | "emphasis" | "strong" | "underline" | "strike" | "highlight" | "insert"
            | "delete" | "subscript" | "superscript" | "small_caps" | "span" | "link"
            | "ruby_pair" | "inline_footnote" | "inline_extension" => Axis::Inline,
            "table" | "table_group" | "table_row" => Axis::Member,
            _ => Axis::Block,
        };
    }
    if matches!(key, "pairs" | "columns") {
        return Axis::Member;
    }
    if matches!(key, "fallback" | "longDescription") && ty(parent) == "block_extension" {
        return Axis::Block;
    }
    if items.first().is_some_and(|node| is_block_type(ty(node))) {
        Axis::Block
    } else {
        Axis::Inline
    }
}

fn is_block_type(kind: &str) -> bool {
    matches!(
        kind,
        "paragraph"
            | "heading"
            | "list"
            | "list_item"
            | "block_quote"
            | "div"
            | "admonition"
            | "directive"
            | "code_block"
            | "raw_block"
            | "table"
            | "line_block"
            | "definition_list"
            | "figure_group"
            | "include"
            | "block_extension"
            | "thematic_break"
    )
}

fn is_structural(kind: &str) -> bool {
    matches!(
        kind,
        "document" | "section" | "table_group" | "table_row" | "table_cell"
    )
}

fn is_container(node: &Value) -> bool {
    matches!(ty(node), "list" | "block_quote" | "div" | "admonition")
}

fn is_unwritten(kind: &str) -> bool {
    matches!(
        kind,
        "comment"
            | "frontmatter"
            | "link_reference_definition"
            | "abbreviation_def"
            | "snippet_definition"
            | "citation_definition"
            | "footnote"
    )
}
