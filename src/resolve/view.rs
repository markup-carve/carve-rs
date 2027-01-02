//! The view of an extension node that resolution visits (C2-X-032): its
//! `children` and slots when a renderer of the render's channel is
//! registered for it or for an extension node whose slots hold it, and its
//! fallback otherwise. Outside a host render no renderer is known, so every
//! extension node takes its fallback, as `parse` does.

use crate::ast::{BlockExtension, ExtensionSlot, Node};
use crate::hash::AddrSet;
use crate::options::Profile;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// The `(name, version)` pairs with a renderer in the channel of a render,
/// and whether its profile admits block and inline extension nodes.
#[derive(Debug, Default)]
pub(crate) struct Renderers {
    pub(crate) names: Vec<(String, String)>,
    /// The `names` whose renderer hands its content lists back to the core.
    pub(crate) forwarding: Vec<(String, String)>,
    /// How each of the `names` uses the slots of its nodes.
    pub(crate) readings: Vec<(String, String, Reading)>,
    pub(crate) block: bool,
    pub(crate) inline: bool,
}

/// How the HTML of a block extension uses the slots of its node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reading {
    /// The renderer receives the node and reads any of it.
    Node,
    /// The renderer hands the lists of the slots back as they stand.
    Lists,
    /// It reads the rows and cells of a list and hands back the blocks of each cell.
    Rows,
    /// It hands back the lists in the slots of the tabs it holds.
    Tabs,
    /// No renderer: the core writes the fallback.
    Fallback,
}

/// The reading of the renderer that takes `x` in the running render.
pub(crate) fn reading(x: &BlockExtension<'_>) -> Reading {
    RENDERERS.with(|renderers| {
        let renderers = renderers.borrow();
        let found = renderers.as_ref().filter(|r| r.block).and_then(|r| {
            r.readings
                .iter()
                .find(|(name, version, _)| name == x.name && version == x.version)
        });
        found.map_or(Reading::Fallback, |(.., reading)| *reading)
    })
}

impl Renderers {
    fn takes(&self, name: &str, version: Option<&str>) -> bool {
        holds(&self.names, name, version)
    }

    const fn admits(&self, block: bool) -> bool {
        if block { self.block } else { self.inline }
    }
}

fn holds(names: &[(String, String)], name: &str, version: Option<&str>) -> bool {
    names
        .iter()
        .any(|(n, v)| n == name && version.is_none_or(|version| version == v))
}

/// The renderers of a render and, per resolve, the extension nodes that stand
/// in a slot of a rendered node, whose renderer writes their views (a tab in
/// `tabs`). The core writes any other extension node without a renderer by
/// its fallback, so only slot members inherit the rendered view.
pub(crate) struct Scope {
    renderers: Arc<Renderers>,
    held: RefCell<AddrSet<usize>>,
}

thread_local! {
    static RENDERERS: RefCell<Option<Arc<Renderers>>> = const { RefCell::new(None) };
    static SCOPE: RefCell<Option<Rc<Scope>>> = const { RefCell::new(None) };
    static REFUSES_BLOCKS: Cell<bool> = const { Cell::new(false) };
}

/// Resolution visits the view that `profile` writes, until the guard drops: the profile may write every block
/// extension in its degraded form (C2-H-165).
pub(crate) fn profile_scope(profile: Profile) -> crate::scoped::RestoreCell<bool> {
    let refuses = !crate::html::profile::admits(profile, "block_extension", true);
    crate::scoped::set(&REFUSES_BLOCKS, refuses)
}

pub(crate) const LIST_TABLE: &str = "carve.listTable";

pub(crate) fn is_claimed_list_table(x: &BlockExtension<'_>) -> bool {
    x.name == LIST_TABLE && x.version == "1"
}

pub(crate) fn slot<'r, 'a>(x: &'r BlockExtension<'a>, name: &str) -> &'r [Node<'a>] {
    let slots = x.slots.as_deref().unwrap_or_default();
    slots
        .iter()
        .find(|slot| slot.name == name)
        .map_or(&[], |slot| &*slot.nodes)
}

/// The caption of a list table that the extension claimed, which its fallback does not hold.
pub(crate) fn list_table_caption<'r, 'a>(x: &'r BlockExtension<'a>) -> &'r [Node<'a>] {
    if is_claimed_list_table(x) {
        slot(x, "caption")
    } else {
        &[]
    }
}

/// The caption that the degraded form of `x` writes in front of its fallback, so resolution visits both.
pub(super) fn degraded_caption<'r, 'a>(x: &'r BlockExtension<'a>) -> &'r [Node<'a>] {
    if REFUSES_BLOCKS.get() {
        list_table_caption(x)
    } else {
        &[]
    }
}

/// Runs `f` with `renderers` as the renderers of the render, in the view its profile writes.
pub(crate) fn with_renderers<T>(renderers: Renderers, f: impl FnOnce() -> T) -> T {
    let _profile = crate::scoped::set(&REFUSES_BLOCKS, !renderers.block);
    let renderers = (!renderers.names.is_empty()).then(|| Arc::new(renderers));
    let _restore = crate::scoped::replace(&RENDERERS, renderers);
    f()
}

/// The renderers of the running render, for a thread that goes on with it.
pub(crate) struct Running {
    renderers: Option<Arc<Renderers>>,
    refuses_blocks: bool,
}

impl Running {
    pub(crate) fn current() -> Self {
        Self {
            renderers: RENDERERS.with_borrow(Clone::clone),
            refuses_blocks: REFUSES_BLOCKS.get(),
        }
    }

    pub(crate) fn run<T>(self, f: impl FnOnce() -> T) -> T {
        let _profile = crate::scoped::set(&REFUSES_BLOCKS, self.refuses_blocks);
        let _renderers = crate::scoped::replace(&RENDERERS, self.renderers);
        f()
    }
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

/// A qualified extension node. A captioned fence keeps its core code block
/// as its children in either view ([`super::order::slot_lists`]).
struct Parts<'r, 'a> {
    name: &'a str,
    version: Option<&'a str>,
    block: bool,
    slots: &'r [ExtensionSlot<'a>],
}

impl<'r, 'a> Parts<'r, 'a> {
    fn of(n: &'r Node<'a>) -> Option<Self> {
        match n {
            Node::BlockExtension(x) => Some(Self {
                name: x.name,
                version: Some(x.version),
                block: true,
                slots: x.slots.as_deref().unwrap_or_default(),
            }),
            Node::InlineExtension(x) if x.name.contains('.') => Some(Self {
                name: x.name,
                version: x.version,
                block: false,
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
            scope.renderers.admits(parts.block)
                && (scope.renderers.takes(parts.name, parts.version)
                    || scope.held.borrow().contains(&super::order::addr(n)))
        })
    })
}

/// The slots of `n` when resolution visits its rendered view; the extension
/// nodes in them take their rendered view as well.
pub(crate) fn rendered_slots<'r, 'a>(n: &'r Node<'a>) -> &'r [ExtensionSlot<'a>] {
    let Some(parts) = Parts::of(n) else { return &[] };
    let slots = parts.slots;
    if slots.is_empty() || !rendered(n) {
        return &[];
    }
    SCOPE.with(|scope| {
        // C2-X-083: the core renders forwarded lists, each extension node in
        // them by its own renderer or fallback.
        if let Some(scope) = scope.borrow().as_ref()
            && !holds(&scope.renderers.forwarding, parts.name, parts.version)
        {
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

#[cfg(test)]
mod tests {
    use super::{Renderers, rendered, rendered_slots, scope, with_renderers};
    use serde_json::json;

    fn renderers(block: bool) -> Renderers {
        Renderers {
            names: vec![("carve.tabs".into(), "1".into())],
            forwarding: Vec::new(),
            readings: Vec::new(),
            block,
            inline: true,
        }
    }

    #[test]
    fn c2_x_032_the_view_follows_renderer_profile_and_slot() -> Result<(), Box<dyn std::error::Error>> {
        let tab = json!({"type": "block_extension", "name": "carve.tab", "version": "1",
            "children": [], "slots": {"body": []}, "fallback": []});
        let tabs = json!({"type": "block_extension", "name": "carve.tabs", "version": "1",
            "children": [tab.clone()], "slots": {"tabs": [tab]}, "fallback": []});
        let owned: crate::ast::owned::Node = crate::ast::owned::from_value(tabs)?;
        let arena = crate::Arena::new();
        let node = owned.in_arena(&arena);
        let crate::ast::Node::BlockExtension(ext) = &node else {
            return Err("not a block extension".into());
        };
        let slots = ext.slots.as_deref().unwrap_or_default();
        let (Some(child), Some(member)) = (ext.children.first(), slots.first().and_then(|s| s.nodes.first())) else {
            return Err("the tree lost its tab".into());
        };
        assert!(!rendered(&node), "no render scope");
        with_renderers(renderers(true), || {
            let _scope = scope();
            assert!(rendered(&node));
            assert!(!rendered(member), "held only once its holder's slots are walked");
            assert_eq!(rendered_slots(&node).len(), 1);
            assert!(rendered(member));
            assert!(!rendered(child), "children do not inherit the view");
        });
        with_renderers(renderers(false), || {
            let _scope = scope();
            assert!(!rendered(&node), "the profile admits no block extension");
        });
        Ok(())
    }
}
