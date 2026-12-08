//! Render losses of structured renderer output (C2-X-085): authored
//! attributes and content nodes report as they do in the core.
use carve::api::{
    self, Carve, Channel, Element, Error, Extension, ExtensionDeclaration, Options, Output,
    RenderContext, Renderer,
};
use serde_json::json;

struct Wrap;

impl Renderer for Wrap {
    fn render(
        &self,
        node: &api::ast::ArenaNode<'_>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        let api::ast::ArenaNode::BlockExtension(ext) = node else {
            return Err(Error::option("wrap", "not a block extension"));
        };
        Ok(Element::new("div")
            .with_attributes(cx.attributes(node))
            .with_child(cx.blocks(&*ext.fallback))
            .into())
    }
}

fn rendered(node: &serde_json::Value) -> api::Rendered {
    let mut host = Carve::new();
    host.register_extension(
        Extension::new(ExtensionDeclaration::new("ex.wrap", "1"))
            .with_renderer(Channel::Interactive, Wrap),
    )
    .unwrap();
    let tree = api::decode_tree(
        &json!({"type": "document", "astVersion": "3.0",
            "extensions": [{"name": "ex.wrap", "version": "1", "required": false, "slots": []}],
            "children": [node]})
        .to_string(),
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    host.render_tree_with_diagnostics(&tree, &Options::default())
        .unwrap()
}

fn denied(r: &api::Rendered) -> usize {
    r.diagnostics
        .iter()
        .filter(|d| d.code == "destination-denied")
        .count()
}

#[test]
fn an_authored_denied_attribute_reports_once() {
    let r = rendered(
        &json!({"type": "block_extension", "name": "ex.wrap", "version": "1",
        "attrs": {"keyValues": [["href", "javascript:x"]]}, "children": [],
        "fallback": [{"type": "paragraph", "children": [{"type": "text", "value": "f"}]}]}),
    );
    assert_eq!(r.html, "<div href=\"\"><p>f</p></div>");
    assert_eq!(denied(&r), 1, "{:?}", r.diagnostics);
}

#[test]
fn a_denied_link_inside_content_reports() {
    let r = rendered(
        &json!({"type": "block_extension", "name": "ex.wrap", "version": "1",
        "children": [],
        "fallback": [{"type": "paragraph", "children": [{"type": "link", "href": "javascript:x",
            "children": [{"type": "text", "value": "go"}]}]}]}),
    );
    assert_eq!(r.html, "<div><p><a href=\"\">go</a></p></div>");
    assert_eq!(denied(&r), 1, "{:?}", r.diagnostics);
}

#[test]
fn an_authored_attribute_inside_content_reports_as_in_the_core() {
    let para = json!({"type": "paragraph", "children": [{"type": "span",
        "attrs": {"keyValues": [["cite", "https://x.org"]]},
        "children": [{"type": "text", "value": "s"}]}]});
    let mut opts = Options::default();
    opts.url_policy = carve::options::UrlPolicy::Allow(vec!["mailto".into()]);
    let core = api::decode_tree(
        &json!({"type": "document", "astVersion": "3.0", "children": [para.clone()]}).to_string(),
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    let direct = Carve::new()
        .render_tree_with_diagnostics(&core, &opts)
        .unwrap();
    let mut host = Carve::new();
    host.register_extension(
        Extension::new(ExtensionDeclaration::new("ex.wrap", "1"))
            .with_renderer(Channel::Interactive, Wrap),
    )
    .unwrap();
    let tree = api::decode_tree(
        &json!({"type": "document", "astVersion": "3.0",
            "extensions": [{"name": "ex.wrap", "version": "1", "required": false, "slots": []}],
            "children": [{"type": "block_extension", "name": "ex.wrap", "version": "1",
                "children": [], "fallback": [para]}]})
        .to_string(),
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    let wrapped = host.render_tree_with_diagnostics(&tree, &opts).unwrap();
    assert_eq!(wrapped.html, format!("<div>{}</div>", direct.html));
    assert_eq!(
        denied(&wrapped),
        denied(&direct),
        "{:?}",
        wrapped.diagnostics
    );
}

#[test]
fn a_text_attribute_of_the_output_is_not_tested() {
    struct Label;
    impl Renderer for Label {
        fn render(
            &self,
            _: &api::ast::ArenaNode<'_>,
            _: &RenderContext<'_>,
        ) -> Result<Output, Error> {
            Ok(Element::new("span")
                .with_attribute("aria-label", "javascript: a tutorial")
                .into())
        }
    }
    let mut host = Carve::new();
    host.register_extension(
        Extension::new(ExtensionDeclaration::new("ex.wrap", "1"))
            .with_renderer(Channel::Interactive, Label),
    )
    .unwrap();
    let tree = api::decode_tree(
        &json!({"type": "document", "astVersion": "3.0",
            "extensions": [{"name": "ex.wrap", "version": "1", "required": false, "slots": []}],
            "children": [{"type": "block_extension", "name": "ex.wrap", "version": "1",
                "children": [], "fallback": []}]})
        .to_string(),
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    let r = host
        .render_tree_with_diagnostics(&tree, &Options::default())
        .unwrap();
    assert_eq!(
        r.html,
        "<span aria-label=\"javascript: a tutorial\"></span>"
    );
    assert_eq!(denied(&r), 0);
}

#[test]
fn repeated_classes_are_written_once() {
    let r = rendered(
        &json!({"type": "block_extension", "name": "ex.wrap", "version": "1",
        "attrs": {"classes": ["a", "b", "a"]}, "children": [], "fallback": []}),
    );
    assert_eq!(r.html, "<div class=\"a b\"></div>");
}

#[test]
fn content_indented_past_the_output_bound_fails_the_check() {
    struct Deep(Output);
    impl Renderer for Deep {
        fn render(
            &self,
            _: &api::ast::ArenaNode<'_>,
            _: &RenderContext<'_>,
        ) -> Result<Output, Error> {
            Ok(self.0.clone())
        }
    }

    let output = Output::from_value(&json!({"type": "content", "block": true,
        "depth": 18_446_744_073_709_551_615_u64,
        "nodes": [{"type": "paragraph", "children": [{"type": "text", "value": "x"}]}]}))
    .unwrap();
    let mut host = Carve::new();
    host.register_extension(
        Extension::new(ExtensionDeclaration::new("ex.wrap", "1"))
            .with_renderer(Channel::Interactive, Deep(output)),
    )
    .unwrap();
    let tree = api::decode_tree(
        &json!({"type": "document", "astVersion": "3.0",
            "extensions": [{"name": "ex.wrap", "version": "1", "required": false, "slots": []}],
            "children": [{"type": "block_extension", "name": "ex.wrap", "version": "1",
                "children": [], "fallback": [{"type": "paragraph",
                    "children": [{"type": "text", "value": "f"}]}]}]})
        .to_string(),
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    let r = host
        .render_tree_with_diagnostics(&tree, &Options::default())
        .unwrap();
    assert_eq!(r.html, "<p>f</p>");
    assert!(
        r.diagnostics
            .iter()
            .any(|d| d.code == "extension-renderer-failed")
    );
}
