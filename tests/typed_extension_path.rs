use carve::api::{
    self, Carve, Channel, Error, Extension, ExtensionDeclaration, Options, RenderContext, Renderer,
};
use serde_json::json;

struct TypedRenderer;

impl Renderer for TypedRenderer {
    fn render(
        &self,
        node: &api::ast::ArenaNode<'_>,
        cx: &RenderContext<'_>,
    ) -> Result<String, Error> {
        Ok(format!("<em{}>typed</em>", cx.attributes_node(node)))
    }
}

#[test]
fn host_uses_typed_renderer_for_block_and_inline_nodes() -> Result<(), Box<dyn std::error::Error>> {
    let mut host = Carve::new();
    let mut extension = Extension::new(ExtensionDeclaration::new("ex.typed", "1"));
    extension
        .renderers
        .push((Channel::Interactive, Box::new(TypedRenderer)));
    host.register_extension(extension)?;
    let value = json!({
        "type": "document", "astVersion": "2.0",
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
    let tree = api::decode_tree(&value.to_string())?;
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
    let mut extension = Extension::new(ExtensionDeclaration::new("ex.typed", "1"));
    extension
        .renderers
        .push((Channel::Interactive, Box::new(TypedRenderer)));
    host.register_extension(extension)?;
    let value = json!({
        "type": "document", "astVersion": "2.0",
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
    let tree = api::decode_tree(&value.to_string())?;
    let html = host.render_tree(&tree, &Options::default())?;
    assert!(html.contains("<em>typed</em>"), "{html}");
    assert!(html.contains("<figcaption>cap</figcaption>"), "{html}");
    Ok(())
}
