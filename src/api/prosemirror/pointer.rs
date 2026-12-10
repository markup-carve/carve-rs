//! Restore editor pointers on typed callback children.

use serde_json::{Map, Value};

type Node = Map<String, Value>;

#[derive(Default)]
pub(super) struct PointerOrigins {
    returned: Vec<(Node, Node)>,
}

impl PointerOrigins {
    pub(super) fn remember(&mut self, clean: Node, raw: Node) {
        self.returned.push((clean, raw));
    }

    pub(super) fn restore(&self, node: &mut Node) {
        for (clean, raw) in &self.returned {
            if node == clean {
                overlay(node, raw);
                return;
            }
        }
        for value in node.values_mut() {
            self.visit(value);
        }
    }

    fn visit(&self, value: &mut Value) {
        match value {
            Value::Object(node) => self.restore(node),
            Value::Array(children) => {
                for child in children {
                    self.visit(child);
                }
            }
            _ => {}
        }
    }
}

fn overlay(node: &mut Map<String, Value>, raw: &Map<String, Value>) {
    if let Some(pointer) = raw.get("$pointer") {
        node.insert("$pointer".into(), pointer.clone());
    }
    for (key, value) in node {
        match (value, raw.get(key)) {
            (Value::Object(child), Some(Value::Object(origin))) => overlay(child, origin),
            (Value::Array(children), Some(Value::Array(origins))) => {
                for (child, origin) in children.iter_mut().zip(origins) {
                    if let (Value::Object(child), Value::Object(origin)) = (child, origin) {
                        overlay(child, origin);
                    }
                }
            }
            _ => {}
        }
    }
}
