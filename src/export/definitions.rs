//! C2-N-053: the definitions that references inside expanded includes resolve to.

use super::common::{children, sv, ty};
use super::list_table::Converted;
use super::places::NodeId;
use serde_json::Value;
use std::collections::HashMap;

/// Each reference inside an expanded include, with the definition
/// its file's scope chain resolves it to.
pub(super) struct ScopedDefinitions<'v>(HashMap<NodeId<'v>, &'v Value>);

impl<'v> ScopedDefinitions<'v> {
    pub fn of(document: &'v Value) -> Self {
        let mut walk = ScopeWalk::default();
        for child in children(document) {
            walk.visit(child);
        }
        Self(walk.found)
    }

    pub fn get(&self, node: &Value) -> Option<&'v Value> {
        self.0.get(&NodeId::of(node)).copied()
    }

    /// The references in the copies that `converted` made resolve as their originals do.
    pub fn copy(&mut self, converted: &Converted<'v>) {
        if self.0.is_empty() {
            return;
        }
        converted.each_copy(&mut |copy, original| {
            if let Some(&definition) = self.0.get(&original) {
                self.0.insert(copy, definition);
            }
        });
    }
}

#[derive(Default)]
struct ScopeWalk<'v> {
    /// The definitions of each expanded include around the node, innermost last.
    scopes: Vec<HashMap<&'v str, &'v Value>>,
    found: HashMap<NodeId<'v>, &'v Value>,
}

impl<'v> ScopeWalk<'v> {
    fn visit(&mut self, node: &'v Value) {
        let kind = ty(node);
        if kind == "include"
            && let Some(list) = node.get("children").and_then(Value::as_array)
        {
            self.scopes.push(file_definitions(list));
            for child in list {
                self.visit(child);
            }
            self.scopes.pop();
            return;
        }
        // Outside an include only blocks can hold one.
        if self.scopes.is_empty() && matches!(kind, "paragraph" | "heading" | "definition_term") {
            return;
        }
        if matches!(kind, "link" | "image") {
            self.resolve(node);
        }
        self.visit_slots(node);
    }

    /// A key no file defines falls back to the top level, as `definition_of` does.
    fn resolve(&mut self, node: &'v Value) {
        let Some(key) = sv(node, "key") else {
            return;
        };
        let definition = self
            .scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(key).copied());
        if let Some(definition) = definition {
            self.found.insert(NodeId::of(node), definition);
        }
    }

    fn visit_slots(&mut self, node: &'v Value) {
        let Some(map) = node.as_object() else {
            return;
        };
        for (key, value) in map {
            if key == "pos" || key == "attrs" {
                continue;
            }
            match value {
                Value::Array(items) => items.iter().for_each(|item| self.visit(item)),
                Value::Object(_) => self.visit(value),
                _ => {}
            }
        }
    }
}

/// The link reference definitions of an included file, first of each key.
fn file_definitions(list: &[Value]) -> HashMap<&str, &Value> {
    let mut scope = HashMap::new();
    for child in list {
        if ty(child) == "link_reference_definition"
            && let Some(key) = sv(child, "key")
        {
            scope.entry(key).or_insert(child);
        }
    }
    scope
}
