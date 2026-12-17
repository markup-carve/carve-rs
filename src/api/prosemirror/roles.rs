//! Decide media roles from the edited content before collecting pointers (C2-B-197 and C2-B-198).
use super::{kit, pointer::ast_children_with_paths_mut, to_tree::Node};
use serde_json::Value;

#[derive(Clone, Copy)]
pub(super) enum Lines {
    Paragraph,
    Single,
}

impl Lines {
    pub(super) fn visit(self, node: &mut Value) {
        match node {
            Value::Object(map) => {
                let paragraph = kit::text(map, "type") == Some("paragraph");
                let cell = kit::text(map, "type") == Some("table_cell");
                if kit::text(map, "type") == Some("image") {
                    self.normalize_alt(map);
                }
                let figure = paragraph && map.contains_key("caption");
                let original = map.remove("$originalMedia");
                let unchanged = original.is_some()
                    && original.as_ref().and_then(Value::as_str) == wrapped_media(map);
                ast_children_with_paths_mut(map, "", &mut |value, field| {
                    if cell || (figure && field == "/children" && !unchanged) {
                        Self::Single.visit(value);
                    } else {
                        self.visit(value);
                    }
                });
                if paragraph {
                    with_role(map, unchanged);
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|item| self.visit(item)),
            _ => {}
        }
    }

    fn normalize_alt(self, image: &mut Node) {
        let original = image.remove("$originalAlt");
        if matches!(self, Self::Paragraph)
            && original.is_some()
            && original.as_ref() == image.get("alt")
        {
            return;
        }
        let Some(Value::String(alt)) = image.get_mut("alt") else {
            return;
        };
        if !alt.contains('\n') {
            return;
        }
        let mut lines = alt.split('\n').peekable();
        let mut out = String::with_capacity(alt.len());
        while let Some(line) = lines.next() {
            let line = if lines.peek().is_some() {
                crate::import::alt_line_end(line)
            } else {
                line
            };
            out.push_str(line);
            if let Some(next) = lines.peek_mut() {
                *next = next.trim_start_matches([' ', '\t']);
                match self {
                    Self::Single => out.push(' '),
                    Self::Paragraph if !out.ends_with('\n') => out.push('\n'),
                    Self::Paragraph => {}
                }
            }
        }
        *alt = out;
    }
}

/// A paragraph that holds one image or one display math, and no other node
/// but blank text and comment lines, reads as an image or math paragraph.
fn with_role(node: &mut Node, unchanged: bool) {
    let captioned = node.contains_key("caption");
    node.remove("role");
    let Some(Value::Array(children)) = node.get_mut("children") else {
        return;
    };
    let blank = |child: &Value| {
        child.get("type").and_then(Value::as_str) == Some("text")
            && child
                .get("value")
                .and_then(Value::as_str)
                .is_some_and(|v| v.trim_matches([' ', '\t']).is_empty())
    };
    let kept: Vec<&Value> = children.iter().filter(|c| !blank(c)).collect();
    // A figure's image or formula may have comment lines behind it, each after a soft break.
    let field = |node: &Value, key: &str, value: &str| node.get(key).is_some_and(|v| v == value);
    let comments = |rest: &[&Value]| {
        rest.chunks(2).all(|pair| match pair {
            [soft, comment] => {
                field(soft, "type", "soft_break")
                    && field(comment, "type", "comment")
                    && field(comment, "form", "line")
            }
            _ => false,
        })
    };
    let [only, rest @ ..] = kept.as_slice() else {
        return;
    };
    if !comments(rest) {
        return;
    }
    let (role, key) = match only.get("type").and_then(Value::as_str) {
        Some("image") => ("image", "alt"),
        Some("math") if only.get("display") == Some(&Value::Bool(true)) => ("math", "value"),
        _ => return,
    };
    let wraps = only
        .get(key)
        .and_then(Value::as_str)
        .is_some_and(|s| s.contains('\n'));
    // Blank siblings are outside the media even when the edit removes its role.
    children.retain(|c| !blank(c));
    if !wraps || unchanged || captioned {
        node.insert("role".into(), role.into());
    }
}

// A loaded typed tree can carry a role for which there is no exact source spelling.
fn wrapped_media(node: &Node) -> Option<&str> {
    let atom = node.get("children")?.get(0)?;
    let value = atom.get("alt").or_else(|| atom.get("value"))?;
    value.as_str().filter(|s| s.contains('\n'))
}

pub(super) fn note_media(node: &Node, fields: &mut Node) {
    if node.contains_key("role")
        && let Some(value) = wrapped_media(node)
    {
        fields.insert("$originalMedia".into(), value.into());
    }
}

pub(super) fn image_fields(node: &Node, omit: &[&str]) -> Node {
    let mut fields = kit::fields(node, omit);
    if let Some(alt) = kit::text(node, "alt").filter(|s| s.contains('\n')) {
        fields.insert("$originalAlt".into(), alt.into());
    }
    fields
}
