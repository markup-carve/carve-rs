//! The extension host of `carve::api` (C2-X-050 to C2-X-055).

use carve::api::{
    self, Carve, Channel, DocumentTransform, Element, Error, Extension, ExtensionDeclaration, Mode,
    Output, ParseOptions, RenderContext, RenderOptions, Renderer, Tree,
};
use serde_json::{Value, json};
use std::sync::Arc;

#[test]
fn included_div_claims_use_the_included_file_opener() {
    let resolver = Arc::new(|request: &carve::include::Request<'_>| {
        let text = match request.path {
            "frag.crv" => "::: details\nBody\n:::\n",
            "nested.crv" => "{{ frag.crv }}\n",
            _ => return Err(carve::include::Cause::NotFound),
        };
        (Ok((text.as_bytes().to_vec(), request.path.to_string())))
            .map(|(text, id)| carve::api::IncludeAnswer::new(text, id))
    });
    let opts = {
        let mut value = RenderOptions::default();
        value.includes = Some(carve::include::Includes::new(resolver));
        value
    };
    let mut host = Carve::new();
    host.register(api::extensions::details(
        api::extensions::DetailsOptions::default(),
    ))
    .unwrap();
    let expected = "<details>\n  <summary>Details</summary>\n  <p>Body</p>\n</details>";
    assert_eq!(host.render("{{ frag.crv }}\n", &opts).unwrap(), expected);
    assert_eq!(host.render("{{ nested.crv }}\n", &opts).unwrap(), expected);
    assert_eq!(
        host.render("::: details\nTop\n:::\n\n{{ frag.crv }}\n", &opts)
            .unwrap(),
        format!("<details>\n  <summary>Details</summary>\n  <p>Top</p>\n</details>\n{expected}")
    );
}

#[test]
fn included_div_claims_survive_one_thousand_source_offsets() {
    let resolver = Arc::new(|request: &carve::include::Request<'_>| {
        let number: usize = request
            .path
            .strip_prefix("case-")
            .and_then(|s| s.strip_suffix(".crv"))
            .and_then(|s| s.parse().ok())
            .ok_or(carve::include::Cause::NotFound)?;
        let prelude = "Before.\n\n".repeat(number % 20);
        let text = format!("{prelude}::: details\nBody\n:::\n");
        (Ok((text.into_bytes(), request.path.to_string())))
            .map(|(text, id)| carve::api::IncludeAnswer::new(text, id))
    });
    let opts = {
        let mut value = RenderOptions::default();
        value.includes = Some(carve::include::Includes::new(resolver));
        value
    };
    let mut host = Carve::new();
    host.register(api::extensions::details(
        api::extensions::DetailsOptions::default(),
    ))
    .unwrap();
    for number in 0..1000 {
        let parent = match (number / 20) % 4 {
            0 => String::new(),
            1 => "Lead.\n\n".into(),
            2 => "::: other\nOther.\n:::\n\n".into(),
            _ => "::: details\nTop\n:::\n\n".into(),
        };
        let input = format!("{parent}{{{{ case-{number}.crv }}}}\n");
        let html = host.render(&input, &opts).unwrap();
        let expected = if parent.starts_with("::: details") {
            2
        } else {
            1
        };
        assert_eq!(
            html.matches("<details>").count(),
            expected,
            "case {number}: {html}"
        );
        assert!(
            !html.contains("<div class=\"details\">"),
            "case {number}: {html}"
        );
    }
}

#[test]
fn standard_tabs_claim_inside_an_include() {
    let resolver = Arc::new(|request: &carve::include::Request<'_>| {
        let text = ":::: tabs\n::: tab \"One\"\nContent.\n:::\n::::\n";
        (Ok((text.as_bytes().to_vec(), request.path.to_string())))
            .map(|(text, id)| carve::api::IncludeAnswer::new(text, id))
    });
    let opts = {
        let mut value = RenderOptions::default();
        value.includes = Some(carve::include::Includes::new(resolver));
        value
    };
    let mut host = Carve::new();
    host.enable_standard(
        "carve.tabs".parse().expect("standard extension name"),
        carve::api::StandardOptions::new().with_renderer(true),
    )
    .unwrap();
    let tree = host
        .parse("{{ tabs.crv }}\n", &opts.parse_options())
        .unwrap();
    let json = api::encode_tree(&tree);
    assert!(json.contains("\"name\":\"carve.tabs\""), "{json}");
}

fn declaration(name: &str) -> ExtensionDeclaration {
    {
        let mut value = ExtensionDeclaration::new("", "");
        value.name = name.into();
        value.version = "1".into();
        value.required = false;
        value.slots = Vec::new();
        value
    }
}

fn declared_tree(names: &[&str], children: &Value) -> Tree {
    let extensions: Vec<Value> = names
        .iter()
        .map(|n| json!({"name": n, "version": "1", "required": false, "slots": []}))
        .collect();
    api::decode_tree(
        &json!({"type": "document", "astVersion": "3.0", "extensions": extensions, "children": children})
            .to_string(),
&api::TreeReadOptions::default(),
    )
    .unwrap()
}

fn para(text: &str) -> Value {
    json!({"type": "paragraph", "children": [{"type": "text", "value": text}]})
}

fn block(name: &str, fallback: &str) -> Value {
    json!({"type": "block_extension", "name": name, "version": "1", "children": [],
        "fallback": [para(fallback)]})
}

/// Inserts `node` after the node at the JSON pointer `after`.
struct Insert {
    after: String,
    node: Value,
}

impl DocumentTransform for Insert {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        let mut value: Value = serde_json::from_str(&api::encode_tree(&view))
            .map_err(|_| Error::option("insert", "the test renderer refuses it"))?;
        let (parent, index) = self.after.rsplit_once('/').unwrap_or_default();
        let index: usize = index
            .parse()
            .map_err(|_| Error::option("insert", "the test renderer refuses it"))?;
        value
            .pointer_mut(parent)
            .and_then(Value::as_array_mut)
            .filter(|list| index < list.len())
            .ok_or(Error::option("insert", "the test renderer refuses it"))?
            .insert(index + 1, self.node.clone());
        api::decode_tree(&value.to_string(), &api::TreeReadOptions::default())
    }
}

fn insert(name: &str, after: &str, node: Value) -> Extension {
    Extension::new(declaration(name)).with_transform(Insert {
        after: after.into(),
        node,
    })
}

fn codes(r: &api::RenderResult) -> Vec<&str> {
    r.diagnostics.iter().map(|e| e.code.as_str()).collect()
}

#[test]
fn c2_x_053_a_transform_inserts_a_declared_node() {
    let tree = declared_tree(&["sample.insert"], &json!([para("A")]));
    let mut carve = Carve::new();
    carve
        .register_extension(insert(
            "sample.insert",
            "/children/0",
            block("sample.insert", "B"),
        ))
        .unwrap();
    let html = carve.render_tree(&tree, &RenderOptions::default()).unwrap();
    assert_eq!(html, "<p>A</p>\n<p>B</p>");
    assert_eq!(
        api::render_tree(&tree, &RenderOptions::default()).unwrap(),
        "<p>A</p>"
    );
}

#[test]
fn c2_x_053_a_later_transform_sees_the_earlier_result() {
    let tree = declared_tree(&["sample.first", "sample.second"], &json!([para("A")]));
    let mut carve = Carve::new();
    carve
        .register_extension(insert(
            "sample.first",
            "/children/0",
            block("sample.first", "B"),
        ))
        .unwrap();
    carve
        .register_extension(insert(
            "sample.second",
            "/children/1",
            block("sample.second", "C"),
        ))
        .unwrap();
    let html = carve.render_tree(&tree, &RenderOptions::default()).unwrap();
    assert_eq!(html, "<p>A</p>\n<p>B</p>\n<p>C</p>");
}

#[test]
fn c2_x_055_a_duplicate_authored_id_fails_the_transform() {
    let mut first = para("A");
    first["attrs"] = json!({"id": "a"});
    let tree = declared_tree(&["sample.first"], &json!([first]));
    let mut node = block("sample.first", "B");
    node["attrs"] = json!({"id": "a"});
    let mut carve = Carve::new();
    carve
        .register_extension(insert("sample.first", "/children/0", node))
        .unwrap();
    let r = carve
        .render_tree_with_diagnostics(&tree, &RenderOptions::default())
        .unwrap();
    assert_eq!(r.html, "<p id=\"a\">A</p>");
    assert_eq!(codes(&r), ["extension-transform-failed"]);
    assert!(r.diagnostics[0].message.contains("sample.first"));
}

struct Failing;

impl DocumentTransform for Failing {
    fn transform(&self, _view: Tree) -> Result<Tree, Error> {
        Err(Error::option("test", "the test renderer refuses it"))
    }
}

#[test]
fn c2_x_050_a_failing_transform_keeps_its_input() {
    let mut carve = Carve::new();
    carve
        .register_extension(Extension::new(declaration("ex.fail")).with_transform(Failing))
        .unwrap();
    let r = carve
        .render_with_diagnostics("x", &RenderOptions::default())
        .unwrap();
    assert_eq!(r.html, "<p>x</p>");
    assert_eq!(codes(&r), ["extension-transform-failed"]);
}

struct Boxed;

impl Renderer for Boxed {
    fn render(&self, node: &api::ast::Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
        let api::ast::Node::BlockExtension(extension) = node else {
            return Err(Error::option("boxed", "the test renderer refuses it"));
        };
        let body = extension
            .slot("body")
            .map_or(&[][..], |body| body.as_slice());
        let tag = if cx.mode() == Mode::Static {
            "aside"
        } else {
            "div"
        };
        Ok(Element::new(tag)
            .with_attribute("class", "b&x")
            .with_child(cx.blocks(body))
            .into())
    }
}

struct Broken;

impl Renderer for Broken {
    fn render(&self, _node: &api::ast::Node, _cx: &RenderContext<'_>) -> Result<Output, Error> {
        Err(Error::option("test", "the test renderer refuses it"))
    }
}

fn boxed_tree() -> Tree {
    let mut node = block("ex.box", "fallback");
    node["slots"] = json!({"body": [para("*inside*")]});
    let tree = json!({"type": "document", "astVersion": "3.0",
        "extensions": [{"name": "ex.box", "version": "1", "required": false, "slots": ["body"]}],
        "children": [node]});
    api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default()).unwrap()
}

fn with_renderer(channel: Channel, renderer: impl Renderer + 'static) -> Carve {
    let mut declaration = declaration("ex.box");
    declaration.slots = vec!["body".into()];
    let mut carve = Carve::new();
    carve
        .register_extension(Extension::new(declaration).with_renderer(channel, renderer))
        .unwrap();
    carve
}

#[test]
fn c2_x_052_the_mode_selects_the_channel() {
    let tree = boxed_tree();
    let interactive = with_renderer(Channel::Interactive, Boxed);
    let r = interactive
        .render_tree_with_diagnostics(&tree, &RenderOptions::default())
        .unwrap();
    assert_eq!(r.html, "<div class=\"b&amp;x\"><p>*inside*</p></div>");
    assert_eq!(r.diagnostics, []);
    let stat = {
        let mut value = RenderOptions::default();
        value.mode = Mode::Static;
        value
    };
    let r = interactive
        .render_tree_with_diagnostics(&tree, &stat)
        .unwrap();
    assert_eq!(r.html, "<p>fallback</p>");
    assert_eq!(codes(&r), ["extension-fallback-rendered"]);
    let build = with_renderer(Channel::BuildTime, Boxed);
    let html = build.render_tree(&tree, &stat).unwrap();
    assert_eq!(html, "<aside class=\"b&amp;x\"><p>*inside*</p></aside>");
}

#[test]
fn c2_x_050_a_failing_renderer_writes_the_fallback() {
    let carve = with_renderer(Channel::Interactive, Broken);
    let r = carve
        .render_tree_with_diagnostics(&boxed_tree(), &RenderOptions::default())
        .unwrap();
    assert_eq!(r.html, "<p>fallback</p>");
    assert_eq!(codes(&r), ["extension-renderer-failed"]);
    let strict = {
        let mut value = RenderOptions::default();
        value.strict_losses = true;
        value
    };
    let err = carve.render_tree(&boxed_tree(), &strict).unwrap_err();
    assert!(matches!(err, Error::Render { .. }));
    let diagnostic = carve
        .render_tree_with_diagnostics(&boxed_tree(), &strict)
        .unwrap();
    assert_eq!(diagnostic.html, "");
    assert!(
        diagnostic.diagnostics.iter().any(|entry| {
            entry.code == "extension-renderer-failed" && entry.severity == "error"
        })
    );
}

#[test]
fn two_renderers_for_one_channel_are_refused() {
    let mut carve = Carve::new();
    let err = carve
        .register_extension({
            Extension::new(declaration("ex.box"))
                .with_renderer(Channel::Interactive, Boxed)
                .with_renderer(Channel::Interactive, Broken)
        })
        .unwrap_err();
    assert!(matches!(err, Error::Option { .. }));
}

#[test]
fn without_extensions_the_host_renders_as_the_free_calls() {
    let carve = Carve::new();
    for src in ["# T\n\nA [^n]\n\n[^n]: note", "x {{ y }}", ""] {
        let o = RenderOptions::default();
        assert_eq!(
            carve.render(src, &o).unwrap(),
            api::render(src, &o).unwrap()
        );
        assert_eq!(
            carve.render_with_diagnostics(src, &o).unwrap(),
            api::render_with_diagnostics(src, &o).unwrap()
        );
    }
}

fn call(request: &Value) -> Value {
    serde_json::from_str(&api::json::call(&request.to_string())).unwrap()
}

#[test]
fn json_host_document_transforms() {
    let tree = json!({"type": "document", "astVersion": "3.0",
        "extensions": [{"name": "sample.insert", "version": "1", "required": false, "slots": []}],
        "children": [para("A")]});
    let out = call(
        &json!({"call": "render", "tree": tree, "host": {"documentTransforms": [
            {"name": "sample.insert", "after": "/children/0", "insert": block("sample.insert", "B")}
        ]}}),
    );
    assert_eq!(out["ok"]["html"], "<p>A</p>\n<p>B</p>");
    let bad = call(&json!({"call": "render", "source": "x", "host": {"renderers": {}}}));
    assert_eq!(bad["error"]["category"], "usage");
    let unnamed = call(&json!({"call": "render", "source": "x",
        "host": {"documentTransforms": [{"after": "/children/0", "insert": para("B")}]}}));
    assert_eq!(unnamed["error"]["name"], "CarveOptionError");
}

struct SeesIds(std::sync::Mutex<Option<String>>);

impl DocumentTransform for SeesIds {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        *self.0.lock().unwrap() = Some(api::encode_tree(&view));
        Ok(view)
    }
}

struct Shared(std::sync::Arc<SeesIds>);

impl DocumentTransform for Shared {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        self.0.transform(view)
    }
}

#[test]
fn c2_x_053_a_transform_receives_the_resolved_view() {
    let seen = std::sync::Arc::new(SeesIds(std::sync::Mutex::new(None)));
    let mut carve = Carve::new();
    carve
        .register_extension({
            Extension::new(declaration("ex.look")).with_transform(Shared(seen.clone()))
        })
        .unwrap();
    let tree = api::parse("# Title", &ParseOptions::default()).unwrap();
    let bare: Value = serde_json::from_str(&api::encode_tree(&tree)).unwrap();
    let mut stripped = bare.clone();
    stripped["children"][0]
        .as_object_mut()
        .unwrap()
        .remove("generatedId");
    let supplied =
        api::decode_tree(&stripped.to_string(), &api::TreeReadOptions::default()).unwrap();
    carve
        .render_tree(&supplied, &RenderOptions::default())
        .unwrap();
    let view = seen.0.lock().unwrap().clone().unwrap();
    assert!(view.contains("\"generatedId\":\"Title\""), "{view}");
}
