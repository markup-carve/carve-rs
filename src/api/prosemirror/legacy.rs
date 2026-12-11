//! Editor nodes the 0.1 bridge read and the 0.2 kit does not write: stock
//! Tiptap `mention`, the 0.1 inline names and inline nodes directly in a
//! table cell. A port of carve-php `ProseMirrorToCarve` (carve#7049, #7057).

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::kit::{self, attrs_of, str_of, type_of, typed};

type Node = Map<String, Value>;

/// Named atoms: name, sigil, tree type, name field.
const NAMED: &[(&str, &str, &str, &str)] = &[
    ("mention", "@", "mention", "target"),
    ("carveMention", "@", "mention", "target"),
    ("carveTag", "#", "tag", "name"),
];

/// Inline nodes that a cell of the 0.1 editor shape holds directly.
const INLINE_LEAVES: &[&str] = &[
    "text",
    "hardBreak",
    "carveSoftBreak",
    "carveMath",
    "carveFootnoteRef",
    "carveInline",
    "mention",
    "carveMention",
    "carveTag",
    "carveLiteral",
    "carveCommentInline",
];

fn named(ty: &str) -> Option<(&'static str, &'static str, &'static str)> {
    NAMED
        .iter()
        .find(|(n, ..)| *n == ty)
        .map(|(_, sigil, tree, field)| (*sigil, *tree, *field))
}

pub(super) fn is_inline_leaf(ty: &str) -> bool {
    INLINE_LEAVES.contains(&ty)
}

/// A name attribute as a string without one leading sigil; '' for anything else.
fn name_of(value: Option<&Value>, sigil: &str) -> String {
    match value {
        Some(Value::String(s)) => s.strip_prefix(sigil).unwrap_or(s).to_string(),
        _ => String::new(),
    }
}

/// The tree node `@name` or `#name` parses to, by that source; `None` when it
/// does not parse to exactly one such node.
#[derive(Default)]
pub(super) struct Spelled {
    cache: BTreeMap<String, Option<Node>>,
}

impl Spelled {
    fn lookup(&mut self, sigil: &str, tree: &str, field: &str, name: &str) -> Option<Node> {
        let source = format!("{sigil}{name}");
        self.cache
            .entry(source)
            .or_insert_with_key(|source| spelled(source, tree, field, name))
            .clone()
    }

    /// The node of a named atom with neither an id nor a label is left out.
    pub(super) fn is_nameless(pm: &Node) -> bool {
        let Some((sigil, ..)) = named(type_str(pm)) else {
            return false;
        };
        let attrs = attrs_of(pm);
        name_of(attrs.get("id"), sigil).is_empty() && name_of(attrs.get("label"), sigil).is_empty()
    }

    /// The tree node of a 0.1 or stock inline; `None` for any other name.
    pub(super) fn leaf(&mut self, pm: &Node) -> Option<Node> {
        let ty = type_str(pm);
        if !is_inline_leaf(ty) {
            return None;
        }
        let attrs = attrs_of(pm);
        if let Some((sigil, tree, field)) = named(ty) {
            let id = name_of(attrs.get("id"), sigil);
            let label = name_of(attrs.get("label"), sigil);
            let name = if id.is_empty() { &label } else { &id };
            return Some(self.lookup(sigil, tree, field, name).unwrap_or_else(|| {
                let mut node = typed("text");
                let shown = if label.is_empty() { &id } else { &label };
                node.insert("value".into(), Value::String(format!("{sigil}{shown}")));
                node
            }));
        }
        match ty {
            "carveLiteral" => {
                let mut node = typed("literal_inline");
                node.insert("value".into(), Value::String(legacy_text(pm, &attrs)));
                Some(node)
            }
            "carveCommentInline" => {
                let braced = attrs.get("delimited") == Some(&Value::Bool(true));
                let mut node = typed("comment");
                let form = if braced { "braced" } else { "line" };
                node.insert("form".into(), Value::String(form.into()));
                node.insert("value".into(), Value::String(legacy_text(pm, &attrs)));
                Some(node)
            }
            _ => None,
        }
    }

    /// The name attributes `leaf` writes: the label when there is no id; both
    /// when they are equal; else the id when it spells the node and the label
    /// when the node falls back to the label as text.
    pub(super) fn carried(&mut self, ty: &str, attrs: &Node) -> Vec<String> {
        let Some((sigil, tree, field)) = named(ty) else {
            return Vec::new();
        };
        let id = name_of(attrs.get("id"), sigil);
        let label = name_of(attrs.get("label"), sigil);
        let names: &[&str] = if id.is_empty() {
            &["label"]
        } else if label == id {
            &["id", "label"]
        } else if label.is_empty() || self.lookup(sigil, tree, field, &id).is_some() {
            &["id"]
        } else {
            &["label"]
        };
        names.iter().map(|s| (*s).to_string()).collect()
    }
}

fn type_str(pm: &Node) -> &str {
    pm.get("type").and_then(Value::as_str).unwrap_or("")
}

fn spelled(source: &str, tree: &str, field: &str, name: &str) -> Option<Node> {
    let parsed = crate::api::parse(source, &crate::api::ParseOptions::default()).ok()?;
    let value = crate::api::deep_json(&crate::api::encode_tree(&parsed)).ok()?;
    let blocks = kit::nodes(value.get("children"));
    let [block] = blocks.as_slice() else {
        return None;
    };
    if type_of(block) != "paragraph" {
        return None;
    }
    let inlines = kit::nodes(block.get("children"));
    let [node] = inlines.as_slice() else {
        return None;
    };
    if type_of(node) != tree || node.get(field).and_then(Value::as_str) != Some(name) {
        return None;
    }
    let mut node = node.clone();
    node.remove("pos");
    Some(node)
}

/// The text of a 0.1 literal or inline comment: its child text, or the
/// legacy `content` attribute.
fn legacy_text(pm: &Node, attrs: &Node) -> String {
    let content = kit::nodes(pm.get("content"));
    if content.is_empty() {
        str_of(attrs.get("content"))
    } else {
        content.iter().map(|c| str_of(c.get("text"))).collect()
    }
}
