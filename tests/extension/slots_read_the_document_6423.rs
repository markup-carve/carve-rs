//! C2-X-032: a renderer writes a slot with the references and notes of the whole document.
use carve::api::extension::{Channel, Element, Extension, Output, RenderContext, Renderer};
use carve::api::{self, Carve, Error, ExtensionDeclaration, RenderOptions};
use serde_json::json;

struct Body;

impl Renderer for Body {
    fn render(&self, node: &api::ast::Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
        let api::ast::Node::BlockExtension(extension) = node else {
            return Err(Error::option("body", "not a block extension"));
        };
        let body = extension
            .slot("body")
            .map_or(&[][..], |body| body.as_slice());
        Ok(Element::new("section").with_child(cx.blocks(body)).into())
    }
}

#[test]
fn a_slot_reads_definitions_behind_it() -> Result<(), Box<dyn std::error::Error>> {
    let mut declaration = ExtensionDeclaration::new("ex.body", "1");
    declaration.slots.push("body".into());
    let mut host = Carve::new();
    host.register_extension(Extension::new(declaration).with_renderer(Channel::Interactive, Body))?;
    let mut tree: serde_json::Value = serde_json::from_str(&api::encode_tree(&api::parse(
        "See [x][r] and a note[^n].\n\n[r]: https://e.org\n\n[^n]: Note.\n",
        &api::ParseOptions::default(),
    )?))?;
    let paragraph = tree["children"][0].take();
    tree["children"][0] = json!({"type": "block_extension", "name": "ex.body", "version": "1",
        "children": [], "slots": {"body": [paragraph]}, "fallback": []});
    tree["extensions"] =
        json!([{"name": "ex.body", "version": "1", "required": false, "slots": ["body"]}]);
    let tree = api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default())?;
    let html = host.render_tree(&tree, &RenderOptions::default())?;
    assert!(
        html.contains("<section><p>See <a href=\"https://e.org\">x</a>"),
        "{html}"
    );
    assert!(
        html.contains("href=\"#fn1\"") && html.contains("<li id=\"fn1\">"),
        "{html}"
    );
    Ok(())
}
