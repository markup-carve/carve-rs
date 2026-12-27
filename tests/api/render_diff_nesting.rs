//! `render_diff` renders the content of a changed inline node once, however many nodes stand around it (C2-H-221).

use carve::api::{
    self, Carve, Channel, Error, Extension, ExtensionDeclaration, Output, RenderContext,
    RenderOptions, Renderer,
};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Counted(Arc<AtomicUsize>);

impl Renderer for Counted {
    fn render(&self, _: &api::ast::Node, _: &RenderContext<'_>) -> Result<Output, Error> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Ok(Output::text("!"))
    }
}

/// A text beside an extension node, with `levels` nodes of `wrappers` around both.
fn tree(levels: usize, wrappers: &[Value], text: &str) -> Result<api::Tree, Error> {
    let mut nodes = json!([
        {"type": "inline_extension", "name": "ex.count", "version": "1", "children": [], "fallback": []},
        {"type": "text", "value": text}
    ]);
    for wrapper in wrappers.iter().cycle().take(levels) {
        let mut outer = wrapper.clone();
        outer["children"] = nodes;
        nodes = json!([outer]);
    }
    let document = json!({"type": "document", "astVersion": "3.0",
        "extensions": [{"name": "ex.count", "version": "1", "required": false, "slots": []}],
        "children": [{"type": "paragraph", "children": nodes}]});
    api::decode_tree(&document.to_string(), &api::TreeReadOptions::default())
}

fn diff(levels: usize, wrappers: &[Value]) -> Result<(String, usize), Error> {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut host = Carve::new();
    host.register_extension(
        Extension::new(ExtensionDeclaration::new("ex.count", "1"))
            .with_renderer(Channel::Interactive, Counted(Arc::clone(&calls))),
    )?;
    let (before, after) = (tree(levels, wrappers, "X")?, tree(levels, wrappers, "Y")?);
    let html = host.render_diff(&before, &after, &RenderOptions::default())?;
    Ok((html, calls.load(Ordering::Relaxed)))
}

#[test]
fn a_change_below_many_nodes_renders_its_content_once() -> Result<(), Error> {
    let wrappers = [
        json!({"type": "span", "attrs": {"classes": ["x"]}}),
        json!({"type": "strong"}),
        json!({"type": "emphasis", "lang": "de"}),
        json!({"type": "inline_extension", "name": "custom"}),
    ];
    let (html, calls) = diff(4, &wrappers)?;
    assert_eq!(
        html,
        "<p><span class=\"ext-custom\"><em lang=\"de\"><strong><span class=\"x\">!\
         <del class=\"carve-diff\">X</del><ins class=\"carve-diff\">Y</ins>\
         </span></strong></em></span></p>"
    );
    assert_eq!(diff(60, &wrappers)?.1, calls);
    Ok(())
}
