//! Decide media roles from the edited content before collecting pointers (C2-B-197 and C2-B-198).
use super::{kit, to_tree::Node};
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
                for (key, value) in map.iter_mut() {
                    if cell || (figure && key == "children") {
                        Self::Single.visit(value);
                    } else {
                        self.visit(value);
                    }
                }
                if paragraph {
                    with_role(map);
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|item| self.visit(item)),
            _ => {}
        }
    }

    fn normalize_alt(self, image: &mut Node) {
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
                line.trim_end_matches([' ', '\t'])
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
fn with_role(node: &mut Node) {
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
    let single_line = |key: &str| {
        kept.first()
            .and_then(|atom| atom.get(key))
            .and_then(Value::as_str)
            .is_none_or(|value| !value.contains('\n'))
    };
    let role = match kept.as_slice() {
        [only, rest @ ..] if comments(rest) => match only.get("type").and_then(Value::as_str) {
            Some("image") if single_line("alt") => Some("image"),
            Some("math")
                if single_line("value") && only.get("display") == Some(&Value::Bool(true)) =>
            {
                Some("math")
            }
            _ => None,
        },
        _ => None,
    };
    if let Some(role) = role {
        // The blank text around the one image or math is not part of the
        // role paragraph's source.
        children.retain(|c| !blank(c));
        node.insert("role".into(), role.into());
    }
}
