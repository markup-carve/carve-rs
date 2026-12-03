//! carve#7425, C2-H-186: an inline element around a line end of a line-block stanza is one copy per line.

use super::dom::Id;
use super::inline::ty;
use super::value::{Map, Value};
use super::{Code, Cx, Limit, Refused};
use crate::snippet::expand::{NODE_COST, budget_of, copy_cost};

/// What a line end inside an inline element does.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LineEnds {
    Keep,
    /// In a stanza of a line block it splits the element (carve#7425).
    Split,
}

/// The children between two breaks, and the break that ends them.
#[derive(Default)]
pub(super) struct Part {
    pub children: Vec<Value>,
    pub end: Option<Value>,
}

fn is_break(child: &Value) -> bool {
    matches!(ty(child), "soft_break" | "hard_break")
}

pub(super) fn parts_at_breaks(children: Vec<Value>) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut part = Part::default();
    for child in children {
        if is_break(&child) {
            part.end = Some(child);
            parts.push(std::mem::take(&mut part));
        } else {
            part.children.push(child);
        }
    }
    parts.push(part);
    parts
}

/// The children of an inline node whose content stands in its line. A note has lines of its own.
pub(super) fn line_children(item: &Value) -> Option<&Vec<Value>> {
    if matches!(ty(item), "inline_footnote" | "citation_group") {
        return None;
    }
    item.get("children").and_then(Value::as_array)
}

fn spans_lines(item: &Value) -> bool {
    line_children(item).is_some_and(|children| children.iter().any(is_break))
}

/// The copy of `item` on one line; an id stays on the first one (C2-M-072).
fn line_copy(item: &Value, children: Vec<Value>, first: bool) -> Value {
    let mut copy = item.clone();
    if let Some(m) = copy.as_object_mut() {
        m.insert("children".into(), Value::Array(children));
        if !first {
            drop_id(m);
        }
    }
    copy
}

fn drop_id(m: &mut Map) {
    let Some(attrs) = m.get_mut("attrs").and_then(Value::as_object_mut) else {
        return;
    };
    attrs.remove("id");
    if attrs.len() == 0 {
        m.remove("attrs");
    }
}

/// C2-M-119: what the copies of inline elements at the line ends of stanzas may still cost in one import.
#[derive(Clone, Copy)]
pub(crate) struct CopyBudget {
    left: usize,
    reported: bool,
}

impl CopyBudget {
    /// The budget of an import of `source_len` bytes.
    pub(crate) fn of(source_len: usize) -> Self {
        Self {
            left: budget_of(source_len),
            reported: false,
        }
    }
}

/// C2-M-119: what a later copy of `item` costs, whose `children` were taken.
fn later_copy_cost(item: &Value) -> usize {
    match item {
        // Only `type` and `children`: most elements, and no tree to convert.
        Value::Object(m) if m.len() == 2 => NODE_COST + ty(item).len(),
        _ => copy_cost(&item.to_json()),
    }
}

impl Cx {
    /// The inline nodes of element `id` with every break at the top, so that it ends a line of the stanza.
    pub(super) fn split_at_breaks(&mut self, nodes: Vec<Value>, id: Id) -> Vec<Value> {
        if !nodes.iter().any(spans_lines) {
            return nodes;
        }
        let mut out = Vec::new();
        for item in nodes {
            if spans_lines(&item) {
                self.split_item(item, id, &mut out);
            } else {
                out.push(item);
            }
        }
        out
    }

    /// A copy that holds nothing is not written; when none holds anything, C2-M-069 reads the empty element.
    fn split_item(&mut self, mut item: Value, id: Id, out: &mut Vec<Value>) {
        let Some(Value::Array(children)) = item.get_mut("children").map(Value::take) else {
            return;
        };
        let parts = parts_at_breaks(children);
        if parts.iter().all(|part| part.children.is_empty()) {
            let empty = line_copy(&item, Vec::new(), true);
            out.extend(self.non_empty(vec![empty], id));
        }
        let mut first = true;
        let mut cost = None;
        for Part { children, end } in parts {
            if !children.is_empty() {
                if first || self.draw_copy(*cost.get_or_insert_with(|| later_copy_cost(&item)), id)
                {
                    out.push(line_copy(&item, children, first));
                } else {
                    out.extend(children);
                }
                first = false;
            }
            out.extend(end);
        }
    }

    /// C2-M-119: draws one copy on the budget of the import; the first copy that does not fit is reported.
    fn draw_copy(&mut self, cost: usize, id: Id) -> bool {
        if let Some(left) = self.copy_budget.left.checked_sub(cost) {
            self.copy_budget.left = left;
            return self.charge_node();
        }
        if !self.copy_budget.reported {
            self.copy_budget.reported = true;
            let tag = self.dom.tag(id).unwrap_or_default();
            let message = format!(
                "A line of a stanza keeps its content without <{tag}>: the copies of elements for the lines reached their budget"
            );
            self.report(id, Code::StructureRepaired, message);
        }
        false
    }

    /// C2-M-114: whether one more node fits the caller's `maxNodes`; [`super::build`] refuses the input where not.
    fn charge_node(&mut self) -> bool {
        match &mut self.spare_nodes {
            Some(0) => self.refused = Some(Refused(String::new(), Some(Limit::Nodes))),
            Some(spare) => *spare -= 1,
            None => {}
        }
        self.refused.is_none()
    }
}
