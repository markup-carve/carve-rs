//! The render hook of a host: the renderer of each extension node and the
//! check of its output (C2-X-050, C2-X-084).

use super::{Content, Error, Host, Value};
use crate::html::{Hooked, ext_output::SharedNotes};

impl crate::html::ExtensionHook for Host<'_> {
    fn enclosing_notes(&self) -> Option<SharedNotes> {
        self.notes.borrow().clone()
    }

    fn replace_enclosing_notes(&self, notes: Option<SharedNotes>) -> Option<SharedNotes> {
        self.notes.replace(notes)
    }

    fn semantic_keys(&self) -> Option<crate::api::extensions::KeyList> {
        self.fields
            .semantic_keys
            .as_ref()
            .map(crate::api::extensions::SemanticKeys::keys)
    }

    fn quotes(&self) -> Option<&crate::resolve::plain::QuoteGlyphs> {
        self.quotes.as_ref()
    }

    fn content(&self, content: &Content) -> crate::html::TreeParts {
        Host::content(self, content)
    }

    fn render(
        &self,
        node: &Value,
        typed: Option<&dyn Fn() -> crate::ast::owned::Node>,
        block: bool,
        depth: usize,
        captioned: bool,
    ) -> Option<Result<Hooked, ()>> {
        let name = node.get("name").and_then(Value::as_str)?;
        let version = node.get("version").and_then(Value::as_str);
        if name == "carve.tabs" && self.standard.tabs_renderer && version == Some("1") {
            let cx = self.context(block, depth, captioned);
            let group = || {
                let count = node
                    .pointer("/slots/tabs")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len);
                self.next_tabs_id(count, self.standard.tabs_aria)
            };
            let owned = typed.map_or_else(
                || crate::ast::owned::from_value(node.clone()).ok(),
                |typed| Some(typed()),
            )?;
            let output = crate::api::standard::tabs_output::render(
                &owned,
                &cx,
                &group,
                self.standard.tabs_aria,
            );
            return Some(
                self.checked(name, output, false)
                    .map(|output| self.hooked(output)),
            );
        }
        if self.standard.renders(name) && version == Some("1") {
            let cx = self.context(block, depth, captioned);
            let owned = typed.map_or_else(
                || crate::ast::owned::from_value(node.clone()).ok(),
                |typed| Some(typed()),
            )?;
            let output = crate::api::img_fence::render(&owned, &cx)
                .ok_or_else(|| Error::option("renderer", "imgFence"));
            return Some(
                self.checked(name, output, false)
                    .map(|output| self.hooked(output)),
            );
        }
        // Captioned extensions arrive here as the inner, caption-free node
        // prepared by the HTML renderer.
        let (renderer, trusted_raw) = self.renderer(name, version)?;
        let owned = match typed {
            Some(typed) => typed(),
            None => crate::ast::owned::from_value(node.clone()).ok()?,
        };
        let cx = self.context(block, depth, captioned);
        let output = crate::resolve::fragment::suspended(|| renderer.render_owned(&owned, &cx));
        Some(
            self.checked(name, output, trusted_raw)
                .map(|output| self.hooked(output)),
        )
    }

    fn render_node(
        &self,
        node: &crate::ast::Node<'_>,
        origin: &crate::html::NodeOrigin<'_, '_>,
        mark_ids: &crate::hash::AddrMap<usize, String>,
        block: bool,
        depth: usize,
        captioned: bool,
    ) -> Option<Option<Result<Hooked, ()>>> {
        let (name, version) = match node {
            crate::ast::Node::BlockExtension(e) => (e.name, Some(e.version)),
            crate::ast::Node::InlineExtension(e) => (e.name, e.version),
            _ => return None,
        };
        let standard =
            (name == "carve.tabs" && self.standard.tabs_renderer) || self.standard.renders(name);
        if standard && version == Some("1") {
            if name == "carve.tabs"
                && let Some(owned) = owned_with_mark_ids(node, origin, mark_ids)
            {
                let value = crate::ast::owned::to_value(&owned).ok()?;
                return Some(crate::html::ExtensionHook::render(
                    self, &value, None, block, depth, captioned,
                ));
            }
            return None;
        }
        let Some((renderer, trusted_raw)) = self.renderer(name, version) else {
            return Some(None);
        };
        let cx = self.context(block, depth, captioned);
        let output = match owned_with_mark_ids(node, origin, mark_ids) {
            Some(owned) => {
                crate::resolve::fragment::suspended(|| renderer.render_owned(&owned, &cx))
            }
            None => {
                crate::resolve::fragment::suspended(|| renderer.render_arena(node, origin, &cx))
            }
        };
        Some(Some(
            self.checked(name, output, trusted_raw)
                .map(|output| self.hooked(output)),
        ))
    }
}

fn owned_with_mark_ids(
    node: &crate::ast::Node<'_>,
    origin: &crate::html::NodeOrigin<'_, '_>,
    marks: &crate::hash::AddrMap<usize, String>,
) -> Option<crate::ast::owned::Node> {
    if marks.is_empty() {
        return None;
    }
    let mut ids = Vec::new();
    collect_mark_ids(node, marks, &mut ids);
    if ids.iter().all(Option::is_none) {
        return None;
    }
    let mut owned = origin.node(node);
    stamp_mark_ids(&mut owned, &mut ids.into_iter());
    Some(owned)
}

// Core rendering of a callback's owned slot makes another tree, so carry the
// parent's allocated mark ids on that copy before the callback receives it.
fn collect_mark_ids(
    node: &crate::ast::Node<'_>,
    marks: &crate::hash::AddrMap<usize, String>,
    ids: &mut Vec<Option<String>>,
) {
    if matches!(
        node,
        crate::ast::Node::FootnoteRef(_) | crate::ast::Node::InlineFootnote(_)
    ) {
        ids.push(marks.get(&crate::resolve::order::addr(node)).cloned());
    }
    node.for_each_child(&mut |child| collect_mark_ids(child, marks, ids));
    let slots = match node {
        crate::ast::Node::BlockExtension(x) => x.slots.as_deref(),
        crate::ast::Node::InlineExtension(x) => x.slots.as_deref(),
        _ => None,
    };
    for slot in slots.into_iter().flatten() {
        for child in slot.nodes.iter() {
            collect_mark_ids(child, marks, ids);
        }
    }
}

fn stamp_mark_ids(
    node: &mut crate::ast::owned::Node,
    ids: &mut impl Iterator<Item = Option<String>>,
) {
    match node {
        crate::ast::owned::Node::FootnoteRef(x) => {
            if let Some(id) = ids.next().flatten() {
                x.attrs.get_or_insert_with(Default::default).id = Some(id);
            }
        }
        crate::ast::owned::Node::InlineFootnote(x) => {
            if let Some(id) = ids.next().flatten() {
                x.attrs.get_or_insert_with(Default::default).id = Some(id);
            }
        }
        _ => {}
    }
    node.for_each_child_mut(&mut |child| stamp_mark_ids(child, ids));
    let slots = match node {
        crate::ast::owned::Node::BlockExtension(x) => x.slots.as_mut(),
        crate::ast::owned::Node::InlineExtension(x) => x.slots.as_mut(),
        _ => None,
    };
    for slot in slots.into_iter().flat_map(|slots| slots.0.iter_mut()) {
        for child in &mut slot.nodes {
            stamp_mark_ids(child, ids);
        }
    }
}
