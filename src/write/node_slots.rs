//! The slots of `data/node-slots.json`: the fields of a node type that hold nodes.

use super::{kind, known, title};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use std::borrow::Cow;
use std::sync::OnceLock;

/// The slot paths of a node type, how each one is read, and whether one of them is the `title` alone.
struct TypeSlots {
    paths: Vec<Vec<String>>,
    reads: Vec<SlotRead>,
    title: bool,
}

/// How a slot path is read, told from the path once per type.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SlotRead {
    Children,
    Title,
    /// One field; no slot name holds a character that a pointer step escapes.
    Field,
    Path,
}

impl SlotRead {
    fn of(path: &[String]) -> Self {
        match path {
            [only] if only == "children" => Self::Children,
            [only] if only == "title" => Self::Title,
            [only] if only != "*" => Self::Field,
            _ => Self::Path,
        }
    }
}

fn slots_table() -> &'static [Option<TypeSlots>] {
    static SLOTS: OnceLock<Vec<Option<TypeSlots>>> = OnceLock::new();
    SLOTS.get_or_init(|| {
        let mut out: Vec<Option<TypeSlots>> = (0..NodeKind::COUNT).map(|_| None).collect();
        for (name, slots) in crate::tables::NODE_SLOTS {
            let Some(at) = known(name) else {
                continue;
            };
            let paths: Vec<Vec<String>> = slots
                .iter()
                .filter(|p| !p.starts_with("metadata."))
                .map(|p| p.split('.').map(str::to_string).collect())
                .collect();
            let reads: Vec<_> = paths.iter().map(|p| SlotRead::of(p)).collect();
            let title = reads.contains(&SlotRead::Title);
            if let Some(slot) = out.get_mut(at) {
                *slot = Some(TypeSlots {
                    paths,
                    reads,
                    title,
                });
            }
        }
        out
    })
}

fn visit_value<'t>(v: V<'t>, step: &str, f: &mut dyn FnMut(Arr<'t>, &str, bool)) {
    if let Some(items) = v.as_array() {
        f(items, step, false);
    } else if v.is_object()
        && v.get("type").is_some()
        && let Some(one) = Arr::one(v)
    {
        f(one, step, true);
    }
}

fn visit_path<'t>(v: V<'t>, parts: &[String], step: &str, f: &mut dyn FnMut(Arr<'t>, &str, bool)) {
    let Some((first, rest)) = parts.split_first() else {
        visit_value(v, step, f);
        return;
    };
    if first == "*" {
        if let Some(items) = v.as_array() {
            for (k, inner) in items.iter().enumerate() {
                visit_path(inner, rest, &join_step(step, &k.to_string()), f);
            }
        } else if v.is_object() {
            v.each(&mut |k, inner| visit_path(inner, rest, &join_step(step, k), f));
        }
        return;
    }
    if let Some(inner) = v.get(first.as_str()) {
        visit_path(inner, rest, &join_step(step, first), f);
    }
}

fn join_step<'a>(step: &str, name: &'a str) -> Cow<'a, str> {
    let key = escaped_key(name);
    if step.is_empty() {
        key
    } else {
        Cow::Owned(format!("{step}/{key}"))
    }
}

pub(in crate::write) fn escaped_key(name: &str) -> Cow<'_, str> {
    if name.contains(['~', '/']) {
        Cow::Owned(name.replace('~', "~0").replace('/', "~1"))
    } else {
        Cow::Borrowed(name)
    }
}

/// The slot paths of a node type, split at their dots, without the metadata slots.
pub fn slot_paths(k: NodeKind) -> &'static [Vec<String>] {
    type_slots(k).map_or(&[], |slots| slots.paths.as_slice())
}

fn type_slots(k: NodeKind) -> Option<&'static TypeSlots> {
    slots_table().get(k as usize)?.as_ref()
}

/// C2-A-024: the slots of a node in their table order; in source order a title
/// precedes the other slots. `f` takes the nodes, the pointer step and whether
/// the slot holds one node.
pub fn for_each_slot<'t>(n: V<'t>, source_order: bool, f: &mut dyn FnMut(Arr<'t>, &str, bool)) {
    let Some(slots) = type_slots(kind(n)) else {
        return;
    };
    if source_order
        && slots.title
        && let Some(t) = title(n)
    {
        f(t, "title", false);
    }
    for (path, read) in slots.paths.iter().zip(&slots.reads) {
        match (read, n) {
            (SlotRead::Title, _) if source_order => {}
            (SlotRead::Children, V::Node(node)) => {
                if let Some(kids) = node.children() {
                    f(Arr::Nodes(kids), "children", false);
                }
            }
            (SlotRead::Path, _) => visit_path(n, path, "", f),
            _ => {
                if let [name] = path.as_slice()
                    && let Some(slot) = n.get(name)
                {
                    visit_value(slot, name, f);
                }
            }
        }
    }
}
