use carve::api::{
    self, Carve, Channel, Element, Error, Extension, ExtensionDeclaration, Options, Output,
    RenderContext, Renderer,
};
use serde_json::json;

struct TypedRenderer;

impl Renderer for TypedRenderer {
    fn render(
        &self,
        node: &api::ast::ArenaNode<'_>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        Ok(Element::new("em")
            .with_attributes(cx.attributes(node))
            .with_child(Output::text("typed"))
            .into())
    }
}

#[test]
fn host_uses_typed_renderer_for_block_and_inline_nodes() -> Result<(), Box<dyn std::error::Error>> {
    let mut host = Carve::new();
    let extension = Extension::new(ExtensionDeclaration::new("ex.typed", "1"))
        .with_renderer(Channel::Interactive, TypedRenderer);
    host.register_extension(extension)?;
    let value = json!({
        "type": "document", "astVersion": "3.0",
        "extensions": [{"name":"ex.typed", "version":"1", "required":false, "slots":[]}],
        "children": [
            {"type":"paragraph", "children":[
                {"type":"inline_extension", "name":"ex.typed", "version":"1",
                 "attrs":{"id":"inline"},
                 "children":[], "fallback":[{"type":"text", "value":"inline fallback"}]}
            ]},
            {"type":"block_extension", "name":"ex.typed", "version":"1",
             "attrs":{"id":"block"},
             "children":[], "fallback":[{"type":"paragraph", "children":[{"type":"text", "value":"block fallback"}]}]}
        ]
    });
    let tree = api::decode_tree(&value.to_string(), &api::TreeReadOptions::default())?;
    let rendered = host.render_tree_with_diagnostics(&tree, &Options::default())?;
    assert_eq!(
        rendered.html,
        "<p><em id=\"inline\">typed</em></p>\n<em id=\"block\">typed</em>"
    );
    Ok(())
}

#[test]
fn captioned_extension_keeps_the_figure_with_a_typed_callback()
-> Result<(), Box<dyn std::error::Error>> {
    let mut host = Carve::new();
    let extension = Extension::new(ExtensionDeclaration::new("ex.typed", "1"))
        .with_renderer(Channel::Interactive, TypedRenderer);
    host.register_extension(extension)?;
    let value = json!({
        "type": "document", "astVersion": "3.0",
        "extensions": [{"name":"ex.typed", "version":"1", "required":false, "slots":[]}],
        "children": [{
            "type":"block_extension", "name":"ex.typed", "version":"1",
            "children": [], "fallback": [{
                "type":"code_block", "syntax":"ts", "value":"x\n",
                "caption":{"type":"caption", "children":[{"type":"paragraph", "children":[
                    {"type":"text", "value":"cap"}
                ]}]}
            }]
        }]
    });
    let tree = api::decode_tree(&value.to_string(), &api::TreeReadOptions::default())?;
    let html = host.render_tree(&tree, &Options::default())?;
    assert!(html.contains("<em>typed</em>"), "{html}");
    assert!(html.contains("<figcaption>cap</figcaption>"), "{html}");
    Ok(())
}

/// The context helpers read the node's own typed children and a decoded slot.
struct Helpers;

impl Renderer for Helpers {
    fn render(
        &self,
        node: &api::ast::ArenaNode<'_>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        let api::ast::ArenaNode::BlockExtension(extension) = node else {
            return Err(Error::option("helpers", "not a block extension"));
        };
        let title: Vec<api::ast::Node> = extension
            .slots
            .and_then(|slots| slots.get("title"))
            .map(|value| carve::ast::owned::wire::from_value(value.clone()))
            .transpose()
            .map_err(|_| Error::option("title slot", "the test renderer refuses it"))?
            .unwrap_or_default();
        Ok(Element::new("section")
            .with_attributes(cx.attributes(node))
            .with_attribute("aria-label", cx.plain_text(title.as_slice()))
            .with_child(Element::new("h2").with_child(cx.inlines(title.as_slice())))
            .with_child(cx.blocks(&*extension.fallback))
            .into())
    }
}

#[test]
fn context_helpers_take_typed_children_and_slots() -> Result<(), Box<dyn std::error::Error>> {
    let mut host = Carve::new();
    let mut declaration = ExtensionDeclaration::new("ex.helpers", "1");
    declaration.slots.push("title".into());
    let extension = Extension::new(declaration).with_renderer(Channel::Interactive, Helpers);
    host.register_extension(extension)?;
    let value = json!({
        "type": "document", "astVersion": "3.0",
        "extensions": [{"name":"ex.helpers", "version":"1", "required":false, "slots":["title"]}],
        "children": [{
            "type":"block_extension", "name":"ex.helpers", "version":"1",
            "attrs": {"id": "h"},
            "slots": {"title": [
                {"type":"text", "value":"A "},
                {"type":"strong", "children":[{"type":"text", "value":"b & c"}]}
            ]},
            "children": [],
            "fallback": [{"type":"paragraph", "children":[{"type":"text", "value":"Body"}]}]
        }]
    });
    let tree = api::decode_tree(&value.to_string(), &api::TreeReadOptions::default())?;
    assert_eq!(
        host.render_tree(&tree, &Options::default())?,
        "<section id=\"h\" aria-label=\"A b &amp; c\"><h2>A <strong>b &amp; c</strong></h2><p>Body</p></section>"
    );
    Ok(())
}
