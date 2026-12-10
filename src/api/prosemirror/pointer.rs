//! Restore editor pointers on typed callback children.

use serde_json::{Map, Value};

type Node = Map<String, Value>;

#[derive(Default)]
pub(super) struct PointerOrigins {
    returned: Vec<(Node, Node, bool)>,
}

impl PointerOrigins {
    pub(super) fn remember(&mut self, clean: Node, raw: Node) {
        self.returned.push((clean, raw, false));
    }

    pub(super) fn restore(&mut self, node: &mut Node) {
        if let Some((_, raw, used)) = self
            .returned
            .iter_mut()
            .find(|(clean, _, used)| !*used && node == clean)
        {
            *used = true;
            overlay(node, raw);
            return;
        }
        for value in node.values_mut() {
            self.visit(value);
        }
    }

    fn visit(&mut self, value: &mut Value) {
        if let Some(node) = value.as_object_mut() {
            self.restore(node);
        } else if let Some(children) = value.as_array_mut() {
            for child in children {
                self.visit(child);
            }
        }
    }
}

fn overlay(node: &mut Map<String, Value>, raw: &Map<String, Value>) {
    if let Some(pointer) = raw.get("$pointer") {
        node.insert("$pointer".into(), pointer.clone());
    }
    for (key, value) in node {
        let Some(origin) = raw.get(key) else { continue };
        if let (Some(child), Some(origin)) = (value.as_object_mut(), origin.as_object()) {
            overlay(child, origin);
        } else if let (Some(children), Some(origins)) = (value.as_array_mut(), origin.as_array()) {
            for (child, origin) in children.iter_mut().zip(origins) {
                if let (Some(child), Some(origin)) = (child.as_object_mut(), origin.as_object()) {
                    overlay(child, origin);
                }
            }
        }
    }
}
