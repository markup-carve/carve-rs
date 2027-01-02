//! Diffed blocks, tables, and captions in render layout.

use super::includes::in_place;
use super::items::fixed;
use super::{
    Diff, Error, Kind, OPEN_DEL, OPEN_INS, Source, Step, Value, align, block_marker,
    captioned_quote, children, compare, compatible, inert, inside, kind, mark_cell, mark_row,
    marker, quote_body, replace_text_element, results_differ, with_inside,
};
use serde_json::json;
use std::ops::Range;
use std::sync::LazyLock;

/// The next part of the table ends the caption, as raw HTML in it can hold a tag of the same name.
static TABLE_CAPTION: LazyLock<regex::Regex> = LazyLock::new(|| {
    fixed(r"(?s)(<caption[^>]*>.*?</caption>)\n *(?:<(?:colgroup|thead|tbody|tfoot)\b|</table>)")
});

/// The caption of the outermost figure or table. The body before the caption of a figure can hold captions of its own,
/// and raw HTML in it a tag of the same name.
fn own_caption(html: &str, table: bool) -> Option<Range<usize>> {
    const CLOSE: &str = "</figcaption>";
    if table {
        let found = TABLE_CAPTION.captures(html)?;
        return found.get(1).map(|caption| caption.range());
    }
    let start = html.rfind("\n  <figcaption")? + 3;
    let end = html.rfind(CLOSE)? + CLOSE.len();
    (start < end).then_some(start..end)
}

/// A definition that only a template of the document writes, never a container.
pub(super) fn is_definition(node: &Value) -> bool {
    matches!(kind(node), "snippet_definition" | "abbreviation_def")
}

/// The one paragraph that a cell holds.
fn cell_text(cell: &Value) -> Option<&Value> {
    let mut blocks = in_place(children(cell));
    let only = blocks.next().filter(|_| blocks.next().is_none())?;
    matches!(kind(only), "paragraph" | "cell_paragraph").then_some(only)
}

impl Diff<'_> {
    /// The blocks of a container, aligned and written without section wrappers.
    fn nested_blocks_html(&self, old: &[&Value], next: &[&Value]) -> Result<String, Error> {
        self.nested.set(self.nested.get() + 1);
        let html = self.blocks_html(old, next);
        self.nested.set(self.nested.get() - 1);
        html
    }

    pub(super) fn blocks(&self, old: &[Value], next: &[Value]) -> Result<String, Error> {
        let (old, next) = (
            in_place(old).collect::<Vec<_>>(),
            in_place(next).collect::<Vec<_>>(),
        );
        self.blocks_html(&old, &next)
    }

    pub(super) fn blocks_html(&self, old: &[&Value], next: &[&Value]) -> Result<String, Error> {
        let mut out = Vec::new();
        for step in align(old.iter().copied(), next.iter().copied(), Some(compatible)) {
            let html = self.block(step)?;
            if !html.is_empty() {
                out.push(html);
            }
        }
        Ok(out.join("\n"))
    }

    pub(super) fn block(&self, step: Step<'_>) -> Result<String, Error> {
        if step.next.or(step.old).is_some_and(is_definition) {
            return Ok(String::new());
        }
        match (step.kind, step.old, step.next) {
            (Kind::Old, Some(old), _) => Ok(block_marker(
                Kind::Old,
                &self.fragment(self.old, old, true)?,
            )),
            (Kind::New, _, Some(next)) => Ok(block_marker(
                Kind::New,
                &self.fragment(self.next, next, false)?,
            )),
            (Kind::Same, Some(old), Some(next)) => self.same_block(old, next),
            // C2-H-219: a pair that the profile writes the same is no change.
            (Kind::Pair, Some(old), Some(next)) if self.next_hidden.is_some() => {
                self.same_block(old, next)
            }
            (Kind::Pair, Some(old), Some(next)) => {
                let after = self.fragment(self.next, next, false)?;
                self.paired_block(old, next, &after)
            }
            _ => Ok(String::new()),
        }
    }

    fn same_block(&self, old: &Value, next: &Value) -> Result<String, Error> {
        let after = self.fragment(self.next, next, false)?;
        let shifted_admonition = super::kind(next) == "admonition"
            && self
                .old_admonition_ranks
                .get(&(std::ptr::from_ref(old) as usize))
                != self
                    .next_admonition_ranks
                    .get(&(std::ptr::from_ref(next) as usize));
        if shifted_admonition {
            return self.paired_block(old, next, &after);
        }
        // Generated ids are outside authored equality, but a neighboring
        // deletion can change the id a surviving block renders.
        if !results_differ(old, next)
            && !self.changed.used_by(old, next)
            && !after.contains("aria-labelledby=")
            && !after.contains(" id=")
        {
            return Ok(after);
        }
        let before = self.fragment(self.old, old, false)?;
        if inert(&compare::number_notes(old, before))
            == inert(&compare::number_notes(next, after.clone()))
        {
            Ok(after)
        } else {
            self.paired_block(old, next, &after)
        }
    }

    fn paired_block(&self, a: &Value, b: &Value, after: &str) -> Result<String, Error> {
        self.in_files(a, b, || self.marked_pair(a, b, after))
    }

    /// Runs `body` with the parts of two paired blocks read in the files of these.
    pub(super) fn in_files<T>(&self, a: &Value, b: &Value, body: impl FnOnce() -> T) -> T {
        self.old_files.within(a, || self.next_files.within(b, body))
    }

    fn marked_pair(&self, a: &Value, b: &Value, after: &str) -> Result<String, Error> {
        if matches!(kind(b), "paragraph" | "heading" | "cell_paragraph") {
            return self.paired_text_block(a, b, after);
        }
        if kind(b) == "table" {
            return self.table(a, b);
        }
        if kind(b) == "block_quote" {
            return self.paired_quote(a, b, after);
        }
        if kind(b) == "list" {
            return self.list(a, b);
        }
        if kind(b) == "definition_list" {
            return self.definition_list(a, b);
        }
        Ok([
            block_marker(Kind::Old, &self.fragment(self.old, a, true)?),
            block_marker(Kind::New, after),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n"))
    }

    fn paired_text_block(&self, a: &Value, b: &Value, after: &str) -> Result<String, Error> {
        // C2-H-019: a paragraph that writes nothing has no element for the marks.
        if after.is_empty() {
            return Ok(block_marker(Kind::Old, &self.fragment(self.old, a, true)?));
        }
        if after.starts_with("<figure") || after.starts_with("<img") {
            if results_differ(&a["children"], &b["children"]) {
                return Ok(format!(
                    "{}\n{}",
                    block_marker(Kind::Old, &self.fragment(self.old, a, true)?),
                    block_marker(Kind::New, after)
                ));
            }
            return self.caption_diff(after, a, b);
        }
        Ok(replace_text_element(
            after,
            &self.inlines(children(a), children(b))?,
        ))
    }

    /// The marked text of two containers that hold one paragraph each, `None` where those are compared as blocks: a
    /// caption stands outside the text, and so do changed attributes, which no mark in the text would show.
    pub(super) fn lone_text(&self, a: &[&Value], b: &[&Value]) -> Result<Option<String>, Error> {
        let ([old], [next]) = (a, b) else {
            return Ok(None);
        };
        let has = |key: &str| old.get(key).is_some() || next.get(key).is_some();
        // An image or equation alone writes no element that would hold the attributes.
        let bare = has("role") && (has("attrs") || has("lang"));
        if kind(old) != "paragraph" || kind(next) != "paragraph" || has("caption") || bare {
            return Ok(None);
        }
        let text = self.in_files(old, next, || self.inlines(children(old), children(next)))?;
        let same = ["attrs", "lang"]
            .iter()
            .all(|key| old.get(key) == next.get(key));
        Ok(Some(text).filter(|text| same || text.contains(OPEN_INS) || text.contains(OPEN_DEL)))
    }

    fn paired_quote(&self, a: &Value, b: &Value, after: &str) -> Result<String, Error> {
        let old_children = in_place(children(a)).collect::<Vec<_>>();
        let next_children = in_place(children(b)).collect::<Vec<_>>();
        let written = match next_children.as_slice() {
            [only] => !self.fragment(self.next, only, false)?.is_empty(),
            _ => false,
        };
        let text = if written {
            self.lone_text(&old_children, &next_children)?
        } else {
            None
        };
        if let Some(text) = text {
            let mut html = replace_text_element(after, &text);
            if after.starts_with("<figure") {
                html = captioned_quote(&html);
            }
            return self.caption_diff(&html, a, b);
        }
        let html = quote_body(
            after,
            &self.nested_blocks_html(&old_children, &next_children)?,
        );
        self.caption_diff(&html, a, b)
    }

    fn table(&self, a: &Value, b: &Value) -> Result<String, Error> {
        let mut html = self.fragment(self.next, b, false)?;
        // A profile that writes no table leaves no row slots to mark.
        if !html.contains("<table") {
            return self.caption_diff(&html, a, b);
        }
        for (name, tag) in [
            ("table_head", "thead"),
            ("table_body", "tbody"),
            ("table_foot", "tfoot"),
        ] {
            let old_group = children(a).iter().find(|n| kind(n) == name);
            let next_group = children(b).iter().find(|n| kind(n) == name);
            if old_group.is_none() && next_group.is_none() {
                continue;
            }
            let empty = json!({"type": name, "children": []});
            let old_group = old_group.unwrap_or(&empty);
            let next_group = next_group.unwrap_or(&empty);
            let rows = self.group_rows(a, b, old_group, next_group)?;
            let body = rows
                .iter()
                .map(|row| format!("    {}", row.replace('\n', "\n    ")))
                .collect::<Vec<_>>()
                .join("\n");
            let group = format!("  <{tag}>\n{body}\n  </{tag}>");
            let re = regex::Regex::new(&format!(r"(?s)  <{tag}[^>]*>.*?  </{tag}>"))
                .expect("fixed group regex");
            if re.is_match(&html) {
                html = re.replace(&html, regex::NoExpand(&group)).into_owned();
            } else {
                let anchor = if tag == "thead" {
                    ["  <tbody", "  <tfoot"]
                        .into_iter()
                        .find_map(|s| html.find(s))
                } else if tag == "tbody" {
                    html.find("  <tfoot")
                } else {
                    None
                };
                let at = anchor.unwrap_or_else(|| html.rfind("</table>").unwrap_or(html.len()));
                html.insert_str(at, &format!("{group}\n"));
            }
        }
        self.caption_diff(&html, a, b)
    }

    fn row_html(
        &self,
        table: &Value,
        group: &Value,
        row: &Value,
        source: Source,
    ) -> Result<String, Error> {
        let mut one_table = table.clone();
        let mut one_group = group.clone();
        one_group["children"] = json!([row]);
        if let Some(parts) = one_table.get_mut("children").and_then(Value::as_array_mut) {
            if let Some(part) = parts.iter_mut().find(|n| kind(n) == kind(group)) {
                *part = one_group;
            } else {
                parts.push(one_group);
            }
        }
        let html = self.source_fragment(source, &one_table)?;
        let tag = match kind(group) {
            "table_head" => "thead",
            "table_body" => "tbody",
            _ => "tfoot",
        };
        let section = html
            .find(&format!("<{tag}"))
            .map_or(html.as_str(), |at| &html[at..]);
        let re = regex::Regex::new(r"(?s)<tr[^>]*>.*?</tr>").expect("fixed row regex");
        Ok(re
            .find(section)
            .map_or(String::new(), |m| m.as_str().to_string()))
    }

    fn group_rows(
        &self,
        old_table: &Value,
        next_table: &Value,
        old_group: &Value,
        next_group: &Value,
    ) -> Result<Vec<String>, Error> {
        let row_html = |source: Source, row: &Value| {
            if source == Source::Next {
                self.row_html(next_table, next_group, row, source)
            } else {
                self.row_html(old_table, old_group, row, source)
            }
        };
        let mut rows = Vec::new();
        for step in align(children(old_group), children(next_group), Some(compatible)) {
            let step = self.settled(step, row_html)?;
            let rendered = match (step.kind, step.old, step.next) {
                (Kind::Old, Some(old), _) => mark_row(&row_html(Source::Deleted, old)?, Kind::Old),
                (Kind::New, _, Some(next)) => mark_row(&row_html(Source::Next, next)?, Kind::New),
                (Kind::Same, _, Some(next)) => row_html(Source::Next, next)?,
                (_, Some(old), Some(next)) => {
                    let before = row_html(Source::Deleted, old)?;
                    let after = row_html(Source::Next, next)?;
                    if children(old).len() == children(next).len() {
                        self.row(old, next, &before, &after)?
                    } else {
                        format!(
                            "{}\n{}",
                            mark_row(&before, Kind::Old),
                            mark_row(&after, Kind::New)
                        )
                    }
                }
                _ => String::new(),
            };
            rows.push(rendered);
        }
        Ok(rows)
    }

    fn row(&self, a: &Value, b: &Value, old_html: &str, html: &str) -> Result<String, Error> {
        let old_cells = children(a);
        let next_cells = children(b);
        let re = regex::Regex::new(r"(?s)<t[dh][^>]*>.*?</t[dh]>").expect("fixed regex");
        let old_parts = re
            .find_iter(old_html)
            .map(|m| m.as_str())
            .collect::<Vec<_>>();
        let next_parts = re.find_iter(html).map(|m| m.as_str()).collect::<Vec<_>>();
        if old_cells.len() != old_parts.len() || next_cells.len() != next_parts.len() {
            return Ok(html.to_string());
        }
        let mut cells = Vec::new();
        let (mut oi, mut ni) = (0, 0);
        for step in align(old_cells, next_cells, Some(compatible)) {
            let before = step.old.map_or("", |_| old_parts[oi]);
            let after = step.next.map_or("", |_| next_parts[ni]);
            oi += usize::from(step.old.is_some());
            ni += usize::from(step.next.is_some());
            let step = self.settled(step, |source, _| {
                Ok(if source == Source::Next {
                    after
                } else {
                    before
                }
                .to_string())
            })?;
            match step.kind {
                Kind::Old => cells.push(mark_cell(before, Kind::Old)),
                Kind::New => cells.push(mark_cell(after, Kind::New)),
                Kind::Same => cells.push(after.to_string()),
                Kind::Pair => cells.push(self.paired_cell(step, before, after)?),
            }
        }
        let (Some(first), Some(last)) = (re.find(html), re.find_iter(html).last()) else {
            return Ok(html.to_string());
        };
        Ok(format!(
            "{}{}{}",
            &html[..first.start()],
            cells.join("").as_str(),
            &html[last.end()..]
        ))
    }

    fn paired_cell(&self, step: Step<'_>, before: &str, after: &str) -> Result<String, Error> {
        let marked = if let (Some(old), Some(next)) =
            (step.old.and_then(cell_text), step.next.and_then(cell_text))
        {
            self.in_files(old, next, || self.inlines(children(old), children(next)))?
        } else {
            // C2-H-220: the cell stays one cell, and its marks stand inside it.
            let old = inert(inside(before));
            marker(Kind::Old, &old) + &marker(Kind::New, inside(after))
        };
        Ok(with_inside(after, &marked))
    }

    fn caption_diff(&self, html: &str, a: &Value, b: &Value) -> Result<String, Error> {
        let (Some(old), Some(next)) = (a.get("caption"), b.get("caption")) else {
            return Ok(html.to_string());
        };
        if !results_differ(old, next) {
            return Ok(html.to_string());
        }
        let (Some(old_para), Some(next_para)) = (children(old).first(), children(next).first())
        else {
            return Ok(html.to_string());
        };
        let Some(found) = own_caption(html, kind(b) == "table") else {
            return Ok(html.to_string());
        };
        let marked = with_inside(
            &html[found.clone()],
            &self.inlines(children(old_para), children(next_para))?,
        );
        Ok(format!(
            "{}{}{}",
            &html[..found.start],
            marked,
            &html[found.end..]
        ))
    }
}
