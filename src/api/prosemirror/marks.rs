//! ProseMirror permits one mark of each type on a text range.

use serde_json::{Map, Value};

type Node = Map<String, Value>;

pub(super) fn unique(marks: &[Node]) -> Vec<Node> {
    let mut out = Vec::with_capacity(marks.len());
    for mark in marks {
        let name = mark_name(mark);
        if !out.iter().any(|existing| mark_name(existing) == name) {
            out.push(mark.clone());
        }
    }
    out
}

fn mark_name(mark: &Node) -> Option<&str> {
    mark.get("type").and_then(|value| value.as_str())
}

impl super::to_tree::Saver {
    pub(super) fn saved_mark(&mut self, mark: &Node, pointer: &str) -> Result<Node, super::Error> {
        use super::kit::{self, attrs_of, carve_of, tree_fields, type_of, typed, with};
        use super::to_tree::invalid;
        use super::to_tree_helpers::destination;

        let ty = type_of(mark);
        let Some((tree, owned)) = kit::by_name(kit::MARKS, &ty) else {
            return Err(invalid(
                pointer,
                format!("ProseMirrorToCarve: no Carve node for the ProseMirror mark \"{ty}\""),
            ));
        };
        let fields = carve_of(mark);
        let mut node = with(typed(tree), tree_fields(&fields));
        let attrs = attrs_of(mark);
        for key in owned {
            if kit::isset(&attrs, key) {
                let mut value = attrs.get(*key).cloned().unwrap_or(Value::Null);
                if *key == "href"
                    && let Some(url) = value.as_str()
                {
                    value = destination(url, node.contains_key("key")).into();
                }
                node.insert((*key).into(), value);
            }
        }
        if let Some(key) = node.get("key").and_then(|v| v.as_str()) {
            if fields.get("$defined") == Some(&true.into()) {
                self.defined.insert(key.to_owned());
            }
            if let Some(address) = fields.get("$address")
                && let Some(href) = node.get("href").and_then(|v| v.as_str())
                && !href.is_empty()
                && address != href
            {
                let url = destination(href, false);
                node.insert("href".into(), url.into());
                for field in ["key", "namespace", "refForm"] {
                    node.remove(field);
                }
            }
        }
        node.insert("children".into(), Value::Array(Vec::new()));
        Ok(node)
    }
}
