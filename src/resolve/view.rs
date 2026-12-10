//! The view of an extension node that resolution visits (C2-X-032): its
//! `children` and slots when a renderer of the render's channel is
//! registered for it or for an extension node whose slots hold it, and its
//! fallback otherwise. Outside a host render no renderer is known, so every
//! extension node takes its fallback, as `parse` does.

use crate::ast::{ExtensionSlot, Node};
use crate::hash::AddrSet;
use std::cell::RefCell;
use std::rc::Rc;

/// The `(name, version)` pairs with a renderer in the channel of a render.
#[derive(Debug, Default)]
pub(crate) struct Renderers(pub(crate) Vec<(String, String)>);

impl Renderers {
    fn takes(&self, name: &str, version: Option<&str>) -> bool {
        self.0
            .iter()
            .any(|(n, v)| n == name && version.is_none_or(|version| version == v))
    }
}

thread_local! {
    static RENDERERS: RefCell<Option<Rc<Renderers>>> = const { RefCell::new(None) };
    /// The addresses of the extension nodes whose rendered view the current
    /// resolve visits.
    static RENDERED: RefCell<Option<Rc<AddrSet<usize>>>> = const { RefCell::new(None) };
}

/// Runs `f` with `renderers` as the renderers of the render.
pub(crate) fn with_renderers<T>(renderers: Renderers, f: impl FnOnce() -> T) -> T {
    let renderers = (!renderers.0.is_empty()).then(|| Rc::new(renderers));
    let _restore = crate::scoped::replace(&RENDERERS, renderers);
    f()
}

/// Marks the extension nodes of `nodes` that take their rendered view until
/// the guard drops.
pub(crate) fn mark(nodes: &[Node<'_>]) -> crate::scoped::Restore<Option<Rc<AddrSet<usize>>>> {
    let set = RENDERERS.with(|r| r.borrow().clone()).map(|renderers| {
        let mut set = AddrSet::default();
        walk(nodes, &renderers, false, &mut set, 1);
        Rc::new(set)
    });
    crate::scoped::replace(&RENDERED, set)
}

/// `held`: `nodes` are a slot of a rendered extension node, whose renderer
/// writes the views of the extension nodes it holds there (a tab in `tabs`);
/// the core writes any other extension node without a renderer by its fallback.
fn walk(nodes: &[Node<'_>], renderers: &Renderers, held: bool, set: &mut AddrSet<usize>, depth: usize) {
    if depth > super::WALK_CAP {
        return;
    }
    for n in nodes {
        match Parts::of(n) {
            Some(parts) if held || renderers.takes(parts.name, parts.version) => {
                set.insert(super::order::addr(n));
                walk(parts.children, renderers, false, set, depth + 1);
                for slot in parts.slots {
                    walk(slot.nodes, renderers, true, set, depth + 1);
                }
            }
            _ => {
                for part in super::order::slot_lists(n) {
                    walk(part, renderers, false, set, depth + 1);
                }
            }
        }
    }
}

/// A qualified extension node that is not a captioned fence, whose children
/// are its core code block.
struct Parts<'r, 'a> {
    name: &'a str,
    version: Option<&'a str>,
    children: &'r [Node<'a>],
    slots: &'r [ExtensionSlot<'a>],
}

impl<'r, 'a> Parts<'r, 'a> {
    fn of(n: &'r Node<'a>) -> Option<Self> {
        match n {
            Node::BlockExtension(x) if super::order::captioned_fence(n).is_none() => Some(Self {
                name: x.name,
                version: Some(x.version),
                children: x.children,
                slots: x.slots.as_deref().unwrap_or_default(),
            }),
            Node::InlineExtension(x) if x.name.contains('.') => Some(Self {
                name: x.name,
                version: x.version,
                children: x.children,
                slots: x.slots.as_deref().unwrap_or_default(),
            }),
            _ => None,
        }
    }
}

/// Whether resolution visits the rendered view of `n`.
pub(crate) fn rendered(n: &Node<'_>) -> bool {
    RENDERED.with(|set| {
        set.borrow()
            .as_ref()
            .is_some_and(|set| set.contains(&super::order::addr(n)))
    })
}

/// The slots of `n` when resolution visits its rendered view.
pub(crate) fn rendered_slots<'r, 'a>(n: &'r Node<'a>) -> &'r [ExtensionSlot<'a>] {
    let slots = match n {
        Node::BlockExtension(x) => x.slots.as_deref(),
        Node::InlineExtension(x) => x.slots.as_deref(),
        _ => None,
    };
    match slots {
        Some(slots) if rendered(n) => slots,
        _ => &[],
    }
}

/// Calls `f` on each node in the slots of `n` when resolution visits its
/// rendered view; `for_each_child_mut` reaches its children already.
pub(crate) fn for_each_slot_node_mut<'a>(n: &mut Node<'a>, f: &mut dyn FnMut(&mut Node<'a>)) {
    let has_slots = match n {
        Node::BlockExtension(x) => x.slots.is_some(),
        Node::InlineExtension(x) => x.slots.is_some(),
        _ => false,
    };
    if !has_slots || !rendered(n) {
        return;
    }
    let slots = match n {
        Node::BlockExtension(x) => x.slots.as_deref_mut(),
        Node::InlineExtension(x) => x.slots.as_deref_mut(),
        _ => None,
    };
    for slot in slots.into_iter().flatten() {
        for c in slot.nodes.iter_mut() {
            f(c);
        }
    }
}
