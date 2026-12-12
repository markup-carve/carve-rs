use carve::api::extensions::{self, ListTableOptions};
use carve::api::{
    self, Carve, Channel, Element, Error, Extension, ExtensionDeclaration, Output, ParseOptions,
    RenderContext, RenderOptions, Renderer, TreeReadOptions,
};
use serde_json::{Value, json};

fn strip_positions(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            fields.remove("pos");
            fields.values_mut().for_each(strip_positions);
        }
        Value::Array(items) => items.iter_mut().for_each(strip_positions),
        _ => {}
    }
}

fn positionless(host: &Carve, source: &str) -> api::Tree {
    let parsed = host
        .parse_with_diagnostics(source, &ParseOptions::default())
        .expect("source parses")
        .tree;
    let mut value: Value = serde_json::from_str(&api::encode_tree(&parsed)).expect("tree encodes");
    strip_positions(&mut value);
    api::decode_tree(&value.to_string(), &TreeReadOptions::default()).expect("tree decodes")
}

#[test]
fn list_table_diff_does_not_expose_synthetic_source_lines() {
    let mut host = Carve::new();
    host.register(extensions::list_table(ListTableOptions::default()))
        .expect("extension registers");
    let mut opts = RenderOptions::default();
    opts.source_lines = true;
    let old = positionless(&host, "P\n");
    let next = positionless(&host, "::: list-table\n- - A\n  - B\n:::\n");
    let whole = host.render_tree(&next, &opts).expect("tree renders");
    let html = host.render_diff(&old, &next, &opts).expect("diff renders");
    assert!(html.contains("<table"), "{html}");
    assert!(!whole.contains("data-source-line"), "{whole}");
    assert!(!html.contains("data-source-line"), "{html}");
}

struct PositionProbe;

impl Renderer for PositionProbe {
    fn render(&self, node: &api::ast::Node, _cx: &RenderContext<'_>) -> Result<Output, Error> {
        let label = if node.pos().is_some() {
            "positioned"
        } else {
            "positionless"
        };
        Ok(Element::new("div").with_child(Output::text(label)).into())
    }
}

#[test]
fn host_renderer_sees_the_original_positionless_node() {
    let mut host = Carve::new();
    let declaration = ExtensionDeclaration::new("ex.position", "1");
    host.register_extension(
        Extension::new(declaration).with_renderer(Channel::Interactive, PositionProbe),
    )
    .expect("extension registers");
    let after = json!({
        "type": "document",
        "astVersion": "3.0",
        "extensions": [{"name": "ex.position", "version": "1", "required": false, "slots": []}],
        "children": [{
            "type": "block_extension",
            "name": "ex.position",
            "version": "1",
            "children": [],
            "fallback": [{"type": "paragraph", "children": [{"type": "text", "value": "fallback"}]}]
        }]
    });
    let before = positionless(&host, "P\n");
    let after = api::decode_tree(&after.to_string(), &TreeReadOptions::default())
        .expect("extension tree decodes");
    let opts = RenderOptions::default();
    let whole = host.render_tree(&after, &opts).expect("tree renders");
    let diff = host
        .render_diff(&before, &after, &opts)
        .expect("diff renders");
    assert!(whole.contains("positionless"), "{whole}");
    assert!(diff.contains("positionless"), "{diff}");
    assert!(!diff.contains("positioned"), "{diff}");
}

struct RoundTripTransform;

impl api::DocumentTransform for RoundTripTransform {
    fn transform(&self, view: api::Tree) -> Result<api::Tree, Error> {
        let text = api::encode_tree(&view).replace("\"Q\"", "\"Z\"");
        api::decode_tree(&text, &TreeReadOptions::default())
    }
}

#[test]
fn host_transform_can_round_trip_a_positionless_diff_view() {
    let mut host = Carve::new();
    host.register_extension(
        Extension::new(ExtensionDeclaration::new("ex.round-trip", "1"))
            .with_transform(RoundTripTransform),
    )
    .expect("extension registers");
    let before = positionless(&host, "P\n");
    let after = positionless(&host, "Q\n");
    let opts = RenderOptions::default();
    let whole = host.render_tree(&after, &opts).expect("tree renders");
    let diff = host
        .render_diff(&before, &after, &opts)
        .expect("diff renders");
    assert!(whole.contains(">Z<"), "{whole}");
    assert!(diff.contains(">Z<"), "{diff}");
}

#[test]
fn transformed_duplicate_equations_keep_distinct_numbers() {
    let mut host = Carve::new();
    host.register_extension(
        Extension::new(ExtensionDeclaration::new("ex.round-trip", "1"))
            .with_transform(RoundTripTransform),
    )
    .expect("extension registers");
    let before = positionless(&host, "P\n");
    let after = positionless(
        &host,
        "$$`x`\n^ Equation #: Same\n\n$$`x`\n^ Equation #: Same\n",
    );
    let html = host
        .render_diff(&before, &after, &RenderOptions::default())
        .expect("diff renders");
    assert!(html.contains("Equation 1"), "{html}");
    assert!(html.contains("Equation 2"), "{html}");
}
