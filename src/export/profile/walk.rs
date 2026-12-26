//! The lists below a node that the profile filters, and the losses of those the export does not write.

use serde_json::Value;
use std::ops::Range;

use super::super::Target;
use super::super::common::{list, sv, ty};
use super::super::kinds::writes_fallback;
use super::super::list_table::{list_table_rows, list_table_title};
use super::super::order::Kind;
use super::super::places::Around;
use super::{Filter, Parent, Special};
use crate::api::ByteRange;

/// The losses found in one list of an extension, by the name of the list.
type Found = Vec<(String, Range<usize>)>;

/// The place and the file of an include whose children are filtered.
type Site<'s> = Option<&'s (Option<ByteRange>, String)>;

impl Filter<'_> {
    pub(super) fn walk(&mut self, node: &mut Value, parent: Parent, depth: usize) {
        let include = (parent.special == Some(Special::Include))
            .then(|| Around::include_site(node))
            .flatten();
        let kind = parent
            .kind
            .at(self.target, || list_table_rows(node).is_some());
        // The slots that no export writes stay as they are.
        let table = parent.special == Some(Special::BlockExtension)
            && self.view.is_none()
            && list_table_title(node).is_some();
        let extension = matches!(ty(node), "block_extension" | "inline_extension");
        let mut found = Found::new();
        let Some(fields) = node.as_object_mut() else {
            return;
        };
        self.kinds.push(kind);
        for (key, value) in fields.iter_mut() {
            // The declarations in `extensions` are no nodes.
            if matches!(key.as_str(), "pos" | "attrs" | "extensions") {
                continue;
            }
            if key == "slots" {
                if table {
                    self.slots(value, parent, depth, &mut found);
                }
                continue;
            }
            let first = self.losses.len();
            let site = include.as_ref().filter(|_| key == "children");
            self.list(key, value, parent, depth, site);
            if extension && first < self.losses.len() {
                found.push((key.clone(), first..self.losses.len()));
            }
        }
        self.kinds.pop();
        for (key, losses) in found.into_iter().rev() {
            if !writes_list(node, &key, self.target) {
                self.losses.drain(losses);
            }
        }
    }

    /// Filters the slots of a list table that the export writes. The object that holds them is a step of its own.
    fn slots(&mut self, slots: &mut Value, parent: Parent, depth: usize, found: &mut Found) {
        let Some(slots) = slots.as_object_mut() else {
            return;
        };
        let len = self.path.len();
        self.path.push_str("/slots");
        self.kinds.push(Kind::Plain);
        for (name, value) in slots.iter_mut() {
            if name != "caption" && self.target != Target::Markdown {
                continue;
            }
            let first = self.losses.len();
            self.list(name, value, parent, depth, None);
            found.push((name.clone(), first..self.losses.len()));
        }
        self.kinds.pop();
        self.path.truncate(len);
    }

    /// Filters the node or the list of nodes that `value`, the field `key` of a node, holds.
    fn list(&mut self, key: &str, value: &mut Value, parent: Parent, depth: usize, site: Site<'_>) {
        let is_list = matches!(value.get(0), Some(first) if first.is_object());
        if !is_list && value.get("type").is_none() {
            return;
        }
        let len = self.path.len();
        self.path.push('/');
        self.path.push_str(key);
        let entered = site.map(|(site, file)| self.around.enter_site(*site, file));
        if let Some(items) = value.as_array_mut() {
            let axis = parent.axis(key, items);
            self.nodes(items, depth + usize::from(parent.container), axis);
        } else {
            self.node(value, depth);
        }
        if let Some(sited) = entered {
            self.around.leave(sited);
        }
        self.path.truncate(len);
    }
}

/// C2-X-036: whether the export writes the list `key` of the extension `node`, whose lists are filtered already.
fn writes_list(node: &Value, key: &str, target: Target) -> bool {
    if target == Target::Markdown && list_table_rows(node).is_some() {
        return !matches!(key, "children" | "fallback");
    }
    match key {
        "rows" => false,
        "children" => {
            let fallback = node.get("fallback").map(|_| list(node, "fallback").len());
            !writes_fallback(ty(node), sv(node, "name"), fallback)
        }
        _ => true,
    }
}
