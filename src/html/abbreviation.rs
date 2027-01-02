//! Roundtrip document templates (C2-H-178, C2-H-216 and C2-H-226).

use super::Renderer;
use crate::ast::{AbbreviationDef, Attrs, Node};
use crate::resolve::fragment;
use crate::snippet::origin::Origin;

impl Renderer<'_, '_> {
    /// Returns the number of blocks consumed at this document position.
    pub(super) fn template_run(
        &mut self,
        list: &[Node],
        index: usize,
        depth: usize,
    ) -> Option<usize> {
        if !self.opts.roundtrip {
            return None;
        }
        let nodes = list.get(index..)?;
        let first = nodes.first()?;
        match first {
            // A fragment of a diff only reads its definitions: the diff writes their templates.
            Node::AbbreviationDef(_) if fragment::in_scope() => None,
            Node::AbbreviationDef(_) => {
                let length = self.abbreviations(list, index);
                let run: Vec<&Node> = nodes.iter().take(length).collect();
                (length > 0).then(|| self.abbreviation_run(&run, depth))
            }
            Node::SnippetDefinition(_) => Some(self.snippet_run(nodes, depth)),
            Node::Frontmatter(_) if self.body_depth.is_none() => {
                let authored = self.document_index(list, index, first)?;
                self.frontmatter_template(first, authored, depth);
                Some(1)
            }
            _ => None,
        }
    }

    /// The length of the run of abbreviation definitions at `index`. C2-N-079: a definition of an
    /// included file gets no template.
    pub(super) fn abbreviations(&self, list: &[Node], index: usize) -> usize {
        let nodes = list.iter().enumerate().skip(index);
        nodes
            .take_while(|(at, node)| {
                matches!(node, Node::AbbreviationDef(_))
                    && self.document_index(list, *at, node).is_some()
            })
            .count()
    }

    /// The place of `node` among the children of the document, `None` for one of an included file.
    /// Flattened includes retain origins even when the supplied tree has no positions.
    fn document_index(&self, list: &[Node], index: usize, node: &Node) -> Option<usize> {
        let origin = self
            .files
            .and_then(|files| files.flat.get(list)?.get(index))
            .or_else(|| crate::snippet::expand::with_side(|side| side?.kept.get(list)?.get(index)));
        match origin {
            Some(Origin::Authored(at)) => Some(at),
            Some(_) => None,
            None if self.files.is_some_and(|files| files.included(node)) => None,
            None => Some(index),
        }
    }

    /// The writer sees one block. Only the original leading YAML may keep its bare opener.
    fn frontmatter_template(&mut self, block: &Node, index: usize, depth: usize) {
        let spelling = self.speller.template_blocks(&[block]);
        for mut loss in spelling.losses {
            if let Some(suffix) = loss
                .path
                .as_deref()
                .and_then(|path| path.strip_prefix("/children/0"))
            {
                loss.path = Some(format!("/children/{index}{suffix}"));
            }
            let at = self.losses.len();
            self.losses.push(loss.code);
            self.spelling_losses.push((at, loss));
        }
        let source = spelling
            .source
            .strip_suffix('\n')
            .unwrap_or(&spelling.source);
        let text = match source.strip_prefix("---\n") {
            Some(rest) if index != 0 => format!("---yaml\n{}", escape_template(rest)),
            _ => escape_template(source),
        };
        self.line(
            depth,
            &format!("<template data-carve-frontmatter>{text}</template>"),
        );
    }

    /// Writes a maximal run and returns its length.
    pub(super) fn abbreviation_run(&mut self, nodes: &[&Node], depth: usize) -> usize {
        let mut source = String::new();
        let mut n = 0;
        for node in nodes {
            let Node::AbbreviationDef(def) = node else {
                break;
            };
            if n > 0 {
                source.push_str("\n\n");
            }
            if !def.key.bytes().all(|b| b.is_ascii_alphanumeric())
                || def.key.is_empty()
                || def.expansion.is_empty()
                || def.expansion.contains('\n')
                || def.expansion.ends_with([' ', '\t'])
            {
                self.losses.push("field-unspellable");
            }
            source.push_str(&definition(def));
            n += 1;
        }
        if n > 0 {
            let text = escape_template(&source);
            self.line(
                depth,
                &format!("<template data-carve-abbreviations>{text}</template>"),
            );
        }
        n
    }
}

fn definition(def: &AbbreviationDef<'_>) -> String {
    let mut out = String::new();
    if let Some(attrs) = attrs_source(def.attrs, def.lang) {
        out.push_str(&attrs);
        out.push('\n');
    }
    out.push_str("*[");
    out.push_str(def.key);
    out.push_str("]: ");
    out.push_str(&def.expansion.replace("\r\n", "\n").replace('\n', " "));
    out
}

fn attrs_source(attrs: Option<&Attrs<'_>>, lang: Option<&str>) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(attrs) = attrs {
        if let Some(id) = attrs.id {
            parts.push(format!("#{id}"));
        }
        for class in attrs.classes {
            if class
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            {
                parts.push(format!(".{class}"));
            } else {
                parts.push(format!("class={}", value_source(class)));
            }
        }
    }
    if let Some(lang) = lang {
        parts.push(format!(":{lang}"));
    }
    if let Some(attrs) = attrs {
        for &(key, value) in attrs.key_values {
            if value.is_empty() && !key.starts_with('_') {
                parts.push(key.to_string());
            } else {
                parts.push(format!("{key}={}", value_source(value)));
            }
        }
    }
    (!parts.is_empty()).then(|| format!("{{{}}}", parts.join(" ")))
}

fn value_source(value: &str) -> String {
    if !value.is_empty()
        && !value
            .chars()
            .any(|c| matches!(c, ' ' | '\t' | '"' | '\\' | '|' | '}'))
    {
        return value.to_string();
    }
    let quoted = value.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{quoted}\"")
}

fn escape_template(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    for c in source.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\u{a0}' => out.push_str("&nbsp;"),
            c if super::esc::rejected(c) => out.push('\u{fffd}'),
            _ => out.push(c),
        }
    }
    out
}

impl Renderer<'_, '_> {
    /// C2-H-216: under `roundtrip` a run of snippet definitions is one template
    /// that holds the run as the canonical writer spells it. A run with a
    /// definition of an included file carries the scope. Returns its length.
    pub(super) fn snippet_run(&mut self, nodes: &[Node], depth: usize) -> usize {
        let run: Vec<&Node> = nodes
            .iter()
            .take_while(|n| matches!(n, Node::SnippetDefinition(_)))
            .collect();
        self.snippet_template(&run, depth);
        run.len()
    }

    /// The template of the snippet definitions in `run`.
    pub(super) fn snippet_template(&mut self, run: &[&Node], depth: usize) {
        let included = crate::snippet::expand::with_side(|side| {
            side.is_some_and(|s| {
                run.iter()
                    .any(|n| s.included_defs.contains(&n.payload_addr()))
            })
        });
        let spelling = self.speller.template_blocks(run);
        self.losses
            .extend(spelling.losses.into_iter().map(|loss| loss.code));
        let text = escape_template(
            spelling
                .source
                .strip_suffix('\n')
                .unwrap_or(&spelling.source),
        );
        let scope = if included {
            " data-carve-snippet-scope=\"include\""
        } else {
            ""
        };
        self.line(
            depth,
            &format!("<template data-carve-snippets{scope}>{text}</template>"),
        );
    }
}
