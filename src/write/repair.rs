//! The saved state and the work budget of a group repair (C2-W-133).

use super::Value;
use super::lost::Places;
use super::node::id;
use super::state;
use super::state::Writer;
use crate::ast::preorder::reverse_from;
use crate::view::{Arr, V};

/// The repair state of a group before its rounds, for the C2-W-088 fallback:
/// only the entries of the group's nodes and their stand-ins, so a document
/// of many groups stays linear.
#[derive(Clone)]
pub(super) struct SavedGroup<'t> {
    lines: Vec<String>,
    /// `None` where no entry or stand-in existed to save: `restore` reads the group itself.
    ids: Option<Vec<usize>>,
    escapes: Vec<(usize, Vec<usize>)>,
    attempts: Vec<(usize, state::Attempt<'t>)>,
    lost: Vec<(usize, Places)>,
    lost_keys: Vec<(usize, Vec<String>)>,
    forms: Vec<(usize, u32)>,
    round_forms: Vec<usize>,
    glued: Vec<usize>,
    braced_anyway: Vec<usize>,
    blank_first: bool,
}

pub(super) fn node_ids(v: V<'_>, out: &mut Vec<usize>) {
    if let V::Json(value) = v {
        json_node_ids(value, out);
    } else if let V::Imp(value) = v {
        json_node_ids(value, out);
    } else if let V::Pos(_) | V::Attrs(_) | V::Marker(_) | V::Task(_) = v {
        // Only scalars and arrays of strings below.
        out.push(id(v));
    } else if let Some(items) = v.as_array() {
        for item in items {
            node_ids(item, out);
        }
    } else if v.is_object() {
        out.push(id(v));
        v.each(&mut |_, value| node_ids(value, out));
    }
}

/// [`node_ids`] of a JSON value, walked without the view.
pub(super) fn json_node_ids<J: crate::view::JsonTree>(root: &J, out: &mut Vec<usize>) {
    let mut open = vec![root];
    while let Some(value) = open.pop() {
        if let Some(items) = value.items() {
            open.extend(items.iter().rev());
        } else if let Some(entries) = value.entries() {
            out.push(id(value.view()));
            let at = open.len();
            open.extend(entries.map(|(_, item)| item));
            reverse_from(&mut open, at);
        }
    }
}

/// The [`node_ids`] of `group`, kept for the last group: the tree does not change while a group is written.
pub(super) fn group_node_ids(w: &Writer<'_>, group: Arr<'_>) -> std::rc::Rc<Vec<usize>> {
    let key = (
        group.first().map_or(0, id),
        group.last().map_or(0, id),
        group.len(),
    );
    let mut kept = w.group_ids.borrow_mut();
    if kept.0 != key {
        let mut ids = Vec::new();
        for node in group {
            node_ids(node, &mut ids);
        }
        *kept = (key, std::rc::Rc::new(ids));
    }
    std::rc::Rc::clone(&kept.1)
}

impl<'t> SavedGroup<'t> {
    pub(super) fn new(w: &Writer<'t>, group: Arr<'_>) -> Self {
        let nothing_saved = w.stand_ins.is_empty()
            && w.sp.escapes.is_empty()
            && w.sp.attempts.is_empty()
            && w.sp.lost.is_empty()
            && w.sp.lost_keys.is_empty()
            && w.forms.is_empty()
            && w.round_forms.is_empty()
            && w.glued.is_empty()
            && w.braced_anyway.is_empty();
        let mut ids = if nothing_saved {
            Vec::new()
        } else {
            group_node_ids(w, group).to_vec()
        };
        let stand_ins: Vec<usize> = ids
            .iter()
            .filter_map(|n| w.stand_ins.get(n))
            .flat_map(|roles| roles.values().map(|n| id(*n)))
            .collect();
        ids.extend(stand_ins);
        let take = |n: &usize| *n;
        // An empty map holds no entry of the group: skip its lookups.
        let some = |empty: bool| if empty { &[][..] } else { ids.as_slice() };
        Self {
            lines: w.lines.clone(),
            escapes: some(w.sp.escapes.is_empty())
                .iter()
                .filter_map(|n| w.sp.escapes.get(n).map(|e| (take(n), e.clone())))
                .collect(),
            attempts: some(w.sp.attempts.is_empty())
                .iter()
                .filter_map(|n| w.sp.attempts.get(n).map(|a| (take(n), a.clone())))
                .collect(),
            lost: some(w.sp.lost.is_empty())
                .iter()
                .filter_map(|n| w.sp.lost.0.get(n).map(|places| (take(n), places.clone())))
                .collect(),
            lost_keys: some(w.sp.lost_keys.is_empty())
                .iter()
                .filter_map(|n| w.sp.lost_keys.get(n).map(|k| (take(n), k.clone())))
                .collect(),
            forms: some(w.forms.is_empty())
                .iter()
                .filter_map(|n| w.forms.get(n).map(|f| (take(n), *f)))
                .collect(),
            round_forms: some(w.round_forms.is_empty())
                .iter()
                .copied()
                .filter(|n| w.round_forms.contains(n))
                .collect(),
            glued: some(w.glued.is_empty())
                .iter()
                .copied()
                .filter(|n| w.glued.contains(n))
                .collect(),
            braced_anyway: some(w.braced_anyway.is_empty())
                .iter()
                .copied()
                .filter(|n| w.braced_anyway.contains(n))
                .collect(),
            blank_first: w.blank_first,
            ids: (!nothing_saved).then_some(ids),
        }
    }

    /// A group no round has written yet.
    pub(super) fn unwritten(w: &Writer<'t>) -> Self {
        Self {
            lines: Vec::new(),
            ids: None,
            escapes: Vec::new(),
            attempts: Vec::new(),
            lost: Vec::new(),
            lost_keys: Vec::new(),
            forms: Vec::new(),
            round_forms: Vec::new(),
            glued: Vec::new(),
            braced_anyway: Vec::new(),
            blank_first: w.blank_first,
        }
    }

    /// Whether the group in `w`, not written since, asks for the text of this state again: the same escapes, and nothing
    /// else in either.
    pub(super) fn is_asked_again(&self, w: &Writer<'_>) -> bool {
        let Some(ids) = self.ids.as_deref() else {
            return false;
        };
        let escapes = || {
            let held = |n: &usize| w.sp.escapes.get(n).map(|offsets| (*n, offsets));
            ids.iter().filter_map(held)
        };
        self.holds_only_escapes()
            && self.blank_first == w.blank_first
            && escapes().eq(self.escapes.iter().map(|(n, offsets)| (*n, offsets)))
            && !asks_beside_escapes(w, ids)
    }

    fn holds_only_escapes(&self) -> bool {
        self.attempts.is_empty()
            && self.lost.is_empty()
            && self.lost_keys.is_empty()
            && self.forms.is_empty()
            && self.round_forms.is_empty()
            && self.glued.is_empty()
            && self.braced_anyway.is_empty()
    }

    /// Whether the pair `node` has its braced form.
    pub(super) fn is_braced(&self, node: usize) -> bool {
        self.braced_anyway.contains(&node)
            || self
                .forms
                .iter()
                .any(|(pair, form)| *pair == node && *form > 0)
    }

    pub(super) fn lines(&self) -> &[String] {
        &self.lines
    }

    pub(super) fn restore(self, w: &mut Writer<'t>, losses: usize, group: Arr<'_>) {
        // Stand-ins made during the rounds belong to the group too.
        let fresh = group_node_ids(w, group);
        let mut ids = self.ids.unwrap_or_else(|| fresh.to_vec());
        let stand_ins: Vec<usize> = fresh
            .iter()
            .filter_map(|n| w.stand_ins.get(n))
            .flat_map(|roles| roles.values().map(|n| id(*n)))
            .collect();
        ids.extend(stand_ins);
        // An empty map holds no entry of the group: skip its lookups.
        for n in &ids {
            if !w.sp.escapes.is_empty() {
                w.sp.escapes.remove(n);
            }
            if !w.sp.attempts.is_empty() {
                w.sp.attempts.remove(n);
            }
            if !w.sp.lost.is_empty() {
                w.sp.lost.remove(*n);
            }
            if !w.sp.lost_keys.is_empty() {
                w.sp.lost_keys.remove(n);
            }
            if !w.forms.is_empty() {
                w.forms.remove(n);
            }
            if !w.round_forms.is_empty() {
                w.round_forms.remove(n);
            }
            if !w.glued.is_empty() {
                w.glued.remove(n);
            }
            if !w.braced_anyway.is_empty() {
                w.braced_anyway.remove(n);
            }
        }
        w.sp.escapes.extend(self.escapes);
        w.sp.attempts.extend(self.attempts);
        w.sp.lost.0.extend(self.lost);
        w.sp.lost_keys.extend(self.lost_keys);
        w.forms.extend(self.forms);
        w.round_forms.extend(self.round_forms);
        w.glued.extend(self.glued);
        w.braced_anyway.extend(self.braced_anyway);
        w.lines = self.lines;
        w.sp.losses.truncate(losses);
        w.blank_first = self.blank_first;
    }
}

/// Whether the repair state holds anything but escapes for one of the nodes `ids`.
fn asks_beside_escapes(w: &Writer<'_>, ids: &[usize]) -> bool {
    // An empty map holds no entry of the group: skip its lookups.
    let any = |is_empty: bool, holds: &dyn Fn(&usize) -> bool| !is_empty && ids.iter().any(holds);
    any(w.sp.attempts.is_empty(), &|n| w.sp.attempts.contains_key(n))
        || any(w.sp.lost.is_empty(), &|n| w.sp.lost.0.contains_key(n))
        || any(w.sp.lost_keys.is_empty(), &|n| {
            w.sp.lost_keys.contains_key(n)
        })
        || any(w.forms.is_empty(), &|n| w.forms.contains_key(n))
        || any(w.round_forms.is_empty(), &|n| w.round_forms.contains(n))
        || any(w.glued.is_empty(), &|n| w.glued.contains(n))
        || any(w.braced_anyway.is_empty(), &|n| w.braced_anyway.contains(n))
}

/// C2-W-133: one repair budget for the whole document, `len` the characters of the document as written.
pub(super) fn repair_budget(len: usize) -> usize {
    WORK_FLOOR.max(len.saturating_mul(WORK_FACTOR))
}

/// The length of a supplied tree as written, over-estimated: every string twice, a few characters per value.
pub(super) fn written_estimate(v: V<'_>) -> usize {
    if let V::Json(value) = v {
        return json_estimate(value);
    }
    if let Some(s) = v.as_str() {
        return s.len().saturating_mul(2).saturating_add(2);
    }
    let mut sum: usize = 2;
    if let Some(items) = v.as_array() {
        for item in items {
            sum = sum.saturating_add(written_estimate(item));
        }
    } else if v.is_object() {
        v.each(&mut |_, value| sum = sum.saturating_add(written_estimate(value)));
    }
    sum
}

/// [`written_estimate`] of a JSON value, walked without the view.
pub(super) fn json_estimate(value: &Value) -> usize {
    match value {
        Value::String(s) => s.len().saturating_mul(2).saturating_add(2),
        Value::Array(items) => items.iter().fold(2, |sum: usize, item| {
            sum.saturating_add(json_estimate(item))
        }),
        Value::Object(map) => map.values().fold(2, |sum: usize, item| {
            sum.saturating_add(json_estimate(item))
        }),
        _ => 2,
    }
}

pub(super) const WORK_FACTOR: usize = 1000;

pub(super) const WORK_FLOOR: usize = 24_000_000;

pub(super) fn refuse_repair(w: &mut Writer<'_>, node: V<'_>) {
    w.sp.losses.push(state::Loss {
        code: "writer-refused",
        message: "the writer could not complete its repair for this block".into(),
        node: Some(id(node)),
        step: None,
        at: None,
        holds_fallback: false,
    });
}
