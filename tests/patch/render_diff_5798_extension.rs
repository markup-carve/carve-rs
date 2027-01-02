use carve::api::extensions::{self, ListTableOptions, SmartQuotesOptions};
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

struct PrependLead;

struct DuplicateFirstCaptionedBlock;

struct AppendAfterShiftedHeading;

struct AppendAfterGermanQuote;

fn has_open_quote(value: &Value) -> bool {
    match value {
        Value::Object(map) => {
            map.get("glyph").and_then(Value::as_str) == Some("„")
                || map.values().any(has_open_quote)
        }
        Value::Array(values) => values.iter().any(has_open_quote),
        _ => false,
    }
}

impl api::DocumentTransform for AppendAfterGermanQuote {
    fn transform(&self, view: api::Tree) -> Result<api::Tree, Error> {
        let value: Value =
            serde_json::from_str(&api::encode_tree(&view)).expect("resolved view encodes");
        if has_open_quote(&value) {
            api::parse("QUOTED\n", &ParseOptions::default())
        } else {
            Ok(view)
        }
    }
}

struct NoopTransform;

impl api::DocumentTransform for NoopTransform {
    fn transform(&self, view: api::Tree) -> Result<api::Tree, Error> {
        Ok(view)
    }
}

#[test]
fn transformed_view_sees_locale_quotes_before_comparison() {
    let mut host = Carve::new();
    let mut quotes = SmartQuotesOptions::default();
    quotes.locale = Some("de".into());
    host.register(extensions::smart_quotes(quotes))
        .expect("smart quotes register");
    host.register_extension(
        Extension::new(ExtensionDeclaration::new("ex.quote", "1"))
            .with_transform(AppendAfterGermanQuote),
    )
    .expect("extension registers");
    let before = positionless(&host, "P\n");
    let after = positionless(&host, "\"Hi\"\n");
    let mut opts = RenderOptions::default();
    opts.smart_typography = true;
    let whole = host.render_tree(&after, &opts).expect("whole tree renders");
    let diff = host
        .render_diff(&before, &after, &opts)
        .expect("diff renders");
    assert!(whole.contains("QUOTED"), "{whole}");
    assert!(diff.contains("QUOTED"), "{diff}");
}

#[test]
fn changed_note_heading_keeps_shift_when_whole_notes_render() {
    let mut host = Carve::new();
    host.register_extension(
        Extension::new(ExtensionDeclaration::new("ex.noop", "1")).with_transform(NoopTransform),
    )
    .expect("extension registers");
    let before = positionless(&host, "P\n");
    let after = positionless(&host, "X[^n]\n\n[^n]: Note\n\n    # H\n");
    let mut opts = RenderOptions::default();
    opts.heading_shift = 1;
    let whole = host.render_tree(&after, &opts).expect("whole tree renders");
    let diff = host
        .render_diff(&before, &after, &opts)
        .expect("diff renders");
    assert!(whole.contains("<h2 id=\"H\">H</h2>"), "{whole}");
    assert!(diff.contains("<h2 id=\"H\">H</h2>"), "{diff}");
}

impl api::DocumentTransform for AppendAfterShiftedHeading {
    fn transform(&self, view: api::Tree) -> Result<api::Tree, Error> {
        let mut value: Value =
            serde_json::from_str(&api::encode_tree(&view)).expect("resolved view encodes");
        let children = value["children"].as_array_mut().expect("document children");
        if children
            .iter()
            .any(|node| node["type"] == "heading" && node["level"] == 2)
        {
            let extra = api::parse("SHIFTED\n", &ParseOptions::default()).expect("extra parses");
            let extra: Value =
                serde_json::from_str(&api::encode_tree(&extra)).expect("extra encodes");
            children.push(extra["children"][0].clone());
        }
        api::decode_tree(&value.to_string(), &TreeReadOptions::default())
    }
}

#[test]
fn transformed_view_sees_heading_shift_before_comparison() {
    let mut host = Carve::new();
    host.register_extension(
        Extension::new(ExtensionDeclaration::new("ex.shift", "1"))
            .with_transform(AppendAfterShiftedHeading),
    )
    .expect("extension registers");
    let before = positionless(&host, "P\n");
    let after = positionless(&host, "# H\n");
    let mut opts = RenderOptions::default();
    opts.heading_shift = 1;
    let whole = host.render_tree(&after, &opts).expect("whole tree renders");
    let diff = host
        .render_diff(&before, &after, &opts)
        .expect("diff renders");
    assert!(whole.contains("SHIFTED"), "{whole}");
    assert!(diff.contains("SHIFTED"), "{diff}");
    assert!(diff.contains("<h2>H</h2>"), "{diff}");
    assert!(!diff.contains("<h3>H</h3>"), "{diff}");
}

impl api::DocumentTransform for DuplicateFirstCaptionedBlock {
    fn transform(&self, view: api::Tree) -> Result<api::Tree, Error> {
        let mut value: Value =
            serde_json::from_str(&api::encode_tree(&view)).expect("resolved view encodes");
        let children = value["children"].as_array_mut().expect("document children");
        if children
            .first()
            .and_then(|block| block.get("caption"))
            .is_some()
        {
            children.insert(0, children[0].clone());
        }
        api::decode_tree(&value.to_string(), &TreeReadOptions::default())
    }
}

#[test]
fn structural_transform_is_compared_once_per_document() {
    let mut host = Carve::new();
    host.register_extension(
        Extension::new(ExtensionDeclaration::new("ex.duplicate", "1"))
            .with_transform(DuplicateFirstCaptionedBlock),
    )
    .expect("extension registers");
    let before = positionless(&host, "P\n");
    let after = positionless(&host, "$$`x`\n^ Equation #: Same\n");
    let html = host
        .render_diff(&before, &after, &RenderOptions::default())
        .expect("diff renders");
    assert_eq!(
        html.matches("<ins class=\"carve-diff\">").count(),
        2,
        "{html}"
    );
    assert!(
        html.contains("<figcaption>Equation 1: Same</figcaption>"),
        "{html}"
    );
    assert!(
        html.contains("<figcaption>Equation 2: Same</figcaption>"),
        "{html}"
    );
}

#[test]
fn structural_transform_matches_manual_whole_tree_diff_for_variants() {
    let mut host = Carve::new();
    host.register_extension(
        Extension::new(ExtensionDeclaration::new("ex.duplicate", "1"))
            .with_transform(DuplicateFirstCaptionedBlock),
    )
    .expect("extension registers");
    let opts = RenderOptions::default();
    for caption in 0..20 {
        for paragraph in 0..10 {
            for trailing in 0..5 {
                let before = positionless(&host, &format!("P{paragraph}\n"));
                let source =
                    format!("$$`x{caption}`\n^ Equation #: C{caption}\n\nTail {trailing}\n");
                let after = positionless(&host, &source);
                let transformed =
                    api::DocumentTransform::transform(&DuplicateFirstCaptionedBlock, after.clone())
                        .expect("manual transform succeeds");
                let expected =
                    api::render_diff(&before, &transformed, &opts).expect("manual diff renders");
                let actual = host
                    .render_diff(&before, &after, &opts)
                    .expect("host diff renders");
                assert_eq!(
                    actual, expected,
                    "caption={caption} paragraph={paragraph} trailing={trailing}"
                );
            }
        }
    }
}

impl api::DocumentTransform for PrependLead {
    fn transform(&self, view: api::Tree) -> Result<api::Tree, Error> {
        let mut value: Value =
            serde_json::from_str(&api::encode_tree(&view)).expect("resolved view encodes");
        let lead = api::parse("Lead\n", &ParseOptions::default()).expect("lead parses");
        let added: Value = serde_json::from_str(&api::encode_tree(&lead)).expect("lead encodes");
        value["children"]
            .as_array_mut()
            .expect("document children")
            .insert(0, added["children"][0].clone());
        api::decode_tree(&value.to_string(), &TreeReadOptions::default())
    }
}

#[test]
fn prepended_sibling_keeps_positionless_equation_order() {
    let mut host = Carve::new();
    host.register_extension(
        Extension::new(ExtensionDeclaration::new("ex.prepend", "1")).with_transform(PrependLead),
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

#[test]
fn transformed_mixed_position_equations_keep_their_numbers() {
    let mut host = Carve::new();
    host.register_extension(
        Extension::new(ExtensionDeclaration::new("ex.round-trip", "1"))
            .with_transform(RoundTripTransform),
    )
    .expect("extension registers");
    let source = "$$`x`\n^ Equation #: Same\n\n$$`x`\n^ Equation #: Same\n";
    let parsed = api::parse(source, &ParseOptions::default()).expect("source parses");
    let mut value: Value = serde_json::from_str(&api::encode_tree(&parsed)).expect("tree encodes");
    strip_positions(&mut value["children"][1]);
    let after = api::decode_tree(&value.to_string(), &TreeReadOptions::default())
        .expect("mixed-position tree decodes");
    let before = positionless(&host, "P\n");
    let html = host
        .render_diff(&before, &after, &RenderOptions::default())
        .expect("diff renders");
    assert!(html.contains("Equation 1"), "{html}");
    assert!(html.contains("Equation 2"), "{html}");
}

struct RenameSecondCaption;

impl api::DocumentTransform for RenameSecondCaption {
    fn transform(&self, view: api::Tree) -> Result<api::Tree, Error> {
        let mut value: Value =
            serde_json::from_str(&api::encode_tree(&view)).expect("resolved view encodes");
        for child in value["children"].as_array_mut().expect("document children") {
            let Some(inlines) = child
                .pointer_mut("/caption/children/0/children")
                .and_then(Value::as_array_mut)
            else {
                continue;
            };
            if inlines.iter().any(|node| node["value"] == ": B") {
                for node in inlines {
                    if node["value"] == "Equation " {
                        node["value"] = json!("Figure ");
                    }
                }
            }
        }
        api::decode_tree(&value.to_string(), &TreeReadOptions::default())
    }
}

#[test]
fn changed_caption_label_does_not_reuse_its_old_number() {
    let mut host = Carve::new();
    host.register_extension(
        Extension::new(ExtensionDeclaration::new("ex.rename-caption", "1"))
            .with_transform(RenameSecondCaption),
    )
    .expect("extension registers");
    let before = positionless(&host, "P\n");
    let after = positionless(&host, "$$`x`\n^ Equation #: A\n\n$$`y`\n^ Equation #: B\n");
    let html = host
        .render_diff(&before, &after, &RenderOptions::default())
        .expect("diff renders");
    assert!(
        html.contains("<figcaption>Figure 1: B</figcaption>"),
        "{html}"
    );
}

/// Writes all fields of its node.
struct Fields;

impl Renderer for Fields {
    fn render(&self, node: &api::ast::Node, _cx: &RenderContext<'_>) -> Result<Output, Error> {
        let text = Output::text(format!("{node:?}"));
        Ok(Element::new("div").with_child(text).into())
    }
}

#[test]
fn a_host_value_with_the_name_of_an_engine_field_is_compared_and_kept() {
    let tree = |field: &str, value: Value| {
        // The copy has a carrier under `roundtrip`.
        let parsed = api::parse("{$s}: k\n\na {{ $s }}\n", &ParseOptions::default());
        let parsed = parsed.expect("source parses");
        let mut doc: Value =
            serde_json::from_str(&api::encode_tree(&parsed)).expect("tree encodes");
        let mut node = json!({
            "type": "block_extension", "name": "ex.value", "version": "1", "children": [],
            "fallback": [{"type": "paragraph", "children": [{"type": "text", "value": "f"}]}]
        });
        node[field] = value;
        doc["extensions"] = json!([
            {"name": "ex.value", "version": "1", "required": false, "slots": []}
        ]);
        doc["children"].as_array_mut().expect("blocks").push(node);
        api::decode_tree(&doc.to_string(), &TreeReadOptions::default()).expect("tree decodes")
    };
    for name in ["snippetCarrier", "srcByteLength", "generatedId"] {
        for field in ["props", "payload", "data"] {
            let value = |word: &str| match field {
                "props" => json!({ name: word }),
                "payload" => json!([{ "format": "f", "value": { name: word } }]),
                _ => json!({ "ex.value": { name: word } }),
            };
            let mut host = Carve::new();
            let declaration = ExtensionDeclaration::new("ex.value", "1");
            host.register_extension(
                Extension::new(declaration).with_renderer(Channel::Interactive, Fields),
            )
            .expect("extension registers");
            for roundtrip in [false, true] {
                let mut opts = RenderOptions::default();
                opts.roundtrip = roundtrip;
                let (old, next) = (tree(field, value("old")), tree(field, value("new")));
                let html = host.render_diff(&old, &next, &opts).expect("diff renders");
                let marked = html.contains("<del") && html.contains("old") && html.contains("new");
                assert!(marked, "{field} {name}: {html}");
                assert_eq!(html.contains("data-carve-snippet="), roundtrip, "{html}");
            }
        }
    }
}
