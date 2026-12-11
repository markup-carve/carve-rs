//! The render hook of a host: the renderer of each extension node and the
//! check of its output (C2-X-050, C2-X-084).

use super::{Content, Error, Host, Output, Value};
use crate::html::Hooked;

impl crate::html::ExtensionHook for Host<'_> {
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
            let html =
                crate::api::standard::render_tabs(node, &cx, &group, self.standard.tabs_aria);
            return Some(
                self.checked(name, html.map(Output::Raw), true)
                    .map(Hooked::unescaped),
            );
        }
        if self.standard.renders(name) && version == Some("1") {
            let cx = self.context(block, depth, captioned);
            let html = crate::api::img_fence::render(node, &|n| cx.attributes_on(n, "img"))
                .ok_or_else(|| Error::option("renderer", "imgFence"));
            return Some(
                self.checked(name, html.map(Output::Raw), true)
                    .map(Hooked::unescaped),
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
            return None;
        }
        let Some((renderer, trusted_raw)) = self.renderer(name, version) else {
            return Some(None);
        };
        let cx = self.context(block, depth, captioned);
        let output =
            crate::resolve::fragment::suspended(|| renderer.render_arena(node, origin, &cx));
        Some(Some(
            self.checked(name, output, trusted_raw)
                .map(|output| self.hooked(output)),
        ))
    }
}
