//! The render hook of a host: the renderer of each extension node and the
//! check of its output (C2-X-050, C2-X-084).

use super::places::{Place, Places, owned_output};
use super::{ArenaRenderer, Content, Error, Host, OpenCall, Output, RenderContext};
use crate::api::standard::tabs_output;
use crate::ast::{Node, owned};
use crate::html::{Hooked, NodeOrigin, ext_output::Enclosing};
use crate::resolve::fragment::suspended;
use crate::snippet::expand::Kept;

impl crate::html::ExtensionHook for Host<'_> {
    fn takes(&self, node: &Node<'_>) -> bool {
        match node {
            Node::BlockExtension(e) => self.selected(e.name, Some(e.version)).is_some(),
            Node::InlineExtension(e) => self.selected(e.name, e.version).is_some(),
            _ => false,
        }
    }

    fn writes_tabs(&self, node: &Node<'_>) -> bool {
        matches!(node, Node::BlockExtension(e)
            if matches!(self.selected(e.name, Some(e.version)), Some(Selected::Tabs)))
    }

    fn enclosing(&self) -> Enclosing {
        self.enclosing.borrow().clone()
    }

    fn replace_enclosing(&self, enclosing: Enclosing) -> Enclosing {
        self.enclosing.replace(enclosing)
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

    fn content(&self, content: &Content, kept: Option<&mut Kept>) -> crate::html::TreeParts {
        self.nested_content(content, kept)
    }

    fn render_owned<'n, 'a>(
        &self,
        node: &owned::Node,
        block: bool,
        depth: usize,
        captioned: bool,
    ) -> Option<Result<Hooked<'n, 'a>, ()>> {
        let (name, version, identity) = match node {
            owned::Node::BlockExtension(e) => {
                (e.name.as_str(), Some(e.version.as_str()), e.identity.get())
            }
            owned::Node::InlineExtension(e) => {
                (e.name.as_str(), e.version.as_deref(), e.identity.get())
            }
            _ => return None,
        };
        let selected = self.selected(name, version)?;
        let Some(call) = self.open.open(identity) else {
            return Some(Err(()));
        };
        let cx = self.context(block, depth, captioned);
        let (output, trusted_raw) = match selected {
            Selected::Tabs => {
                let output = owned_output(node, |node, origin, places| {
                    self.tabs(node, origin, places, &cx)
                });
                (output, false)
            }
            Selected::ImgFence => (img_fence(node, &cx), false),
            Selected::Registered(renderer, trusted_raw) => {
                let output = suspended(|| renderer.render_owned(node, &cx));
                (output, trusted_raw)
            }
        };
        Some(self.finished(output, Vec::new(), trusted_raw, call))
    }

    fn render_node<'n, 'a>(
        &self,
        node: &'n Node<'a>,
        origin: &NodeOrigin<'_, '_>,
        block: bool,
        depth: usize,
        captioned: bool,
    ) -> Option<Result<Hooked<'n, 'a>, ()>> {
        let (name, version, identity) = match node {
            Node::BlockExtension(e) => (e.name, Some(e.version), &e.identity),
            Node::InlineExtension(e) => (e.name, e.version, &e.identity),
            _ => return None,
        };
        // C2-N-075: a slot keeps its include nodes, which only an owned copy takes apart.
        if origin.slot_include {
            return self.render_owned(&origin.node(node), block, depth, captioned);
        }
        let selected = self.selected(name, version)?;
        let Some(call) = self.open.open(identity.get()) else {
            return Some(Err(()));
        };
        let cx = self.context(block, depth, captioned);
        let places = Places::default();
        let (output, trusted_raw) = match selected {
            Selected::Tabs => (self.tabs(node, origin, &places, &cx), false),
            Selected::ImgFence => (img_fence(&origin.node(node), &cx), false),
            Selected::Registered(renderer, trusted_raw) => {
                let output = suspended(|| renderer.render_arena(node, origin, &places, &cx));
                (output, trusted_raw)
            }
        };
        Some(self.finished(output, places.into_inner(), trusted_raw, call))
    }
}

/// The renderer that takes a node.
enum Selected<'h> {
    Tabs,
    ImgFence,
    Registered(&'h dyn ArenaRenderer, bool),
}

fn img_fence(node: &owned::Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
    crate::api::img_fence::render(node, cx).ok_or_else(|| Error::option("renderer", "imgFence"))
}

impl Host<'_> {
    fn selected(&self, name: &str, version: Option<&str>) -> Option<Selected<'_>> {
        if version == Some("1") {
            if name == "carve.tabs" && self.standard.tabs_renderer {
                return Some(Selected::Tabs);
            }
            if self.standard.renders(name) {
                return Some(Selected::ImgFence);
            }
        }
        let (renderer, trusted_raw) = self.renderer(name, version)?;
        Some(Selected::Registered(renderer, trusted_raw))
    }

    fn tabs<'n, 'a>(
        &self,
        node: &'n Node<'a>,
        origin: &NodeOrigin<'_, '_>,
        places: &Places<'n, 'a>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        let aria = self.standard.tabs_aria;
        tabs_output::Tabs {
            origin,
            places,
            cx,
            aria,
        }
        .render(node, &|count| self.call.next_tabs_id(count, aria))
    }

    fn finished<'n, 'a>(
        &self,
        output: Result<Output, Error>,
        places: Vec<Place<'n, 'a>>,
        trusted_raw: bool,
        call: OpenCall,
    ) -> Result<Hooked<'n, 'a>, ()> {
        Self::checked(output, &places, trusted_raw).map(|output| self.hooked(output, places, call))
    }
}
