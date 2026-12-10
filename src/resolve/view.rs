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

/// The renderers of a render and, per resolve, the extension nodes that stand
/// in a slot of a rendered node, whose renderer writes their views (a tab in
/// `tabs`). The core writes any other extension node without a renderer by
/// its fallback, so only slot members inherit the rendered view.
pub(crate) struct Scope {
    renderers: Rc<Renderers>,
    held: RefCell<AddrSet<usize>>,
}

thread_local! {
    static RENDERERS: RefCell<Option<Rc<Renderers>>> = const { RefCell::new(None) };
    static SCOPE: RefCell<Option<Rc<Scope>>> = const { RefCell::new(None) };
}

/// Runs `f` with `renderers` as the renderers of the render.
pub(crate) fn with_renderers<T>(renderers: Renderers, f: impl FnOnce() -> T) -> T {
    let renderers = (!renderers.0.is_empty()).then(|| Rc::new(renderers));
    let _restore = crate::scoped::replace(&RENDERERS, renderers);
    f()
}

/// Opens the view scope of one resolve or clear pass, until the guard drops.
/// Every walk of the pass goes from a node to its slots, so a slot member is
/// held before it is visited.
pub(crate) fn scope() -> crate::scoped::Restore<Option<Rc<Scope>>> {
    let scope = RENDERERS.with(|r| r.borrow().clone()).map(|renderers| {
        Rc::new(Scope {
            renderers,
            held: RefCell::new(AddrSet::default()),
        })
    });
    crate::scoped::replace(&SCOPE, scope)
}

/// A qualified extension node that is not a captioned fence, whose children
/// are its core code block.
struct Parts<'r, 'a> {
    name: &'a str,
    version: Option<&'a str>,
    slots: &'r [ExtensionSlot<'a>],
}

impl<'r, 'a> Parts<'r, 'a> {
    fn of(n: &'r Node<'a>) -> Option<Self> {
        match n {
            Node::BlockExtension(x) if super::order::captioned_fence(n).is_none() => Some(Self {
                name: x.name,
                version: Some(x.version),
                slots: x.slots.as_deref().unwrap_or_default(),
            }),
            Node::InlineExtension(x) if x.name.contains('.') => Some(Self {
                name: x.name,
                version: x.version,
                slots: x.slots.as_deref().unwrap_or_default(),
            }),
            _ => None,
        }
    }
}

/// Whether resolution visits the rendered view of `n`.
pub(crate) fn rendered(n: &Node<'_>) -> bool {
    let Some(parts) = Parts::of(n) else {
        return false;
    };
    SCOPE.with(|scope| {
        scope.borrow().as_ref().is_some_and(|scope| {
            scope.renderers.takes(parts.name, parts.version)
                || scope.held.borrow().contains(&super::order::addr(n))
        })
    })
}

/// The slots of `n` when resolution visits its rendered view; the extension
/// nodes in them take their rendered view as well.
pub(crate) fn rendered_slots<'r, 'a>(n: &'r Node<'a>) -> &'r [ExtensionSlot<'a>] {
    let slots = Parts::of(n).map_or(&[][..], |parts| parts.slots);
    if slots.is_empty() || !rendered(n) {
        return &[];
    }
    SCOPE.with(|scope| {
        if let Some(scope) = scope.borrow().as_ref() {
            let mut held = scope.held.borrow_mut();
            for c in slots.iter().flat_map(|slot| &*slot.nodes) {
                if Parts::of(c).is_some() {
                    held.insert(super::order::addr(c));
                }
            }
        }
    });
    slots
}

/// Calls `f` on each node in the slots of `n` when resolution visits its
/// rendered view; `for_each_child_mut` reaches its children already.
pub(crate) fn for_each_slot_node_mut<'a>(n: &mut Node<'a>, f: &mut dyn FnMut(&mut Node<'a>)) {
    if rendered_slots(n).is_empty() {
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
