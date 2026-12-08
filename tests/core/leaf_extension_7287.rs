//! Port of carve-js f3e3a890 and d1b8358c (carve#7287): the leaf extension
//! line `::name[label]{attrs}` (C2-B-238, C2-B-239).

use carve::api::{self, Carve, Options, WriteOptions, json::call};
use carve::export::{self, ExportOptions};
use serde_json::{Value, json};

fn render(source: &str) -> String {
    carve::render(source, &carve::options::Options::default())
}

fn children(source: &str) -> Value {
    let tree: Value = serde_json::from_str(&carve::tree_json(
        source,
        &carve::options::Options::default(),
    ))
    .unwrap();
    tree["children"].clone()
}

fn format(source: &str) -> String {
    Carve::new()
        .format(source, &carve::api::FormatOptions::default())
        .unwrap()
}

fn write(tree: &Value) -> Value {
    serde_json::from_str(&call(
        &json!({"call": "writeWithDiagnostics", "tree": tree}).to_string(),
    ))
    .unwrap()
}

fn leaf_doc(children: &Value) -> Value {
    json!({"type": "document", "astVersion": "3.0", "children": [
        {"type": "leaf_extension", "name": "a", "children": children},
    ]})
}

fn codes(response: &Value) -> Vec<String> {
    response["ok"]["diagnostics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| d["code"].as_str().map(str::to_string))
        .collect()
}

#[test]
fn c2_b_238_parses_a_label_and_merges_attributes_in_source_order() {
    let source = "{#v .first}\n::a[x *y*]{.last k=v}\n";
    let node = &children(source)[0];
    assert_eq!(node["type"], "leaf_extension");
    assert_eq!(node["name"], "a");
    assert_eq!(node["attrs"]["id"], "v");
    assert_eq!(node["attrs"]["classes"], json!(["first", "last"]));
    assert_eq!(node["attrs"]["keyValues"], json!([["k", "v"]]));
    assert_eq!(
        render(source),
        "<div id=\"v\" class=\"ext-a first last\" k=\"v\">x <strong>y</strong></div>"
    );
}

#[test]
fn c2_b_238_label_keeps_its_leading_space() {
    assert_eq!(render("::a[ x ]  \n"), "<div class=\"ext-a\"> x</div>");
}

#[test]
fn c2_b_239_lazy_line_and_line_block_line_stay_text() {
    assert_eq!(children("p\n::a[x]\n")[0]["type"], "paragraph");
    assert_eq!(children("\\::a[x]\n")[0]["type"], "paragraph");
    let block = &children("::: |\n::a[x]\n:::\n")[0];
    assert_eq!(block["type"], "line_block");
    assert_eq!(block["children"][0]["children"][0]["value"], "::a[x]");
}

#[test]
fn c2_b_238_opens_inside_block_containers() {
    for source in [
        "- ::a[x]\n",
        "> ::a[x]\n",
        "::: box\n::a[x]\n:::\n",
        "[^n]: ::a[x]\n",
        ":: t\n: ::a[x]\n",
    ] {
        assert!(
            children(source)
                .to_string()
                .contains("\"type\":\"leaf_extension\""),
            "{source}"
        );
    }
}

#[test]
fn c2_b_238_shapes_that_are_no_leaf_line() {
    for source in [
        "::a[x] tail\n",
        "::a\n",
        "::a-[x]\n",
        "::a[x\n",
        "::a[x]{.b\n",
    ] {
        assert_eq!(children(source)[0]["type"], "paragraph", "{source}");
    }
    assert_eq!(children("::a[x [y] \\] z]\n")[0]["type"], "leaf_extension");
}

#[test]
fn c2_b_238_writes_label_brackets_that_keep_the_line() {
    let text = |v: &str| json!({"type": "text", "value": v});
    let out = write(&leaf_doc(&json!([text("[x]y]")])));
    assert_eq!(out["ok"]["output"], "::a[[x]y\\]]\n");
    assert!(codes(&out).is_empty());
    let out = write(&leaf_doc(&json!([text("x[y")])));
    assert_eq!(out["ok"]["output"], "::a[x\\[y]\n");
    let out = write(&leaf_doc(&json!([
        text("x["),
        {"type": "strong", "children": [text("y")]},
        text("]"),
    ])));
    assert_eq!(out["ok"]["output"], "::a[x[*y*]]\n");
    let out = write(&leaf_doc(&json!([text("[x](y)")])));
    assert_eq!(out["ok"]["output"], "::a[\\[x\\](y)]\n");
    let out = write(&leaf_doc(&json!([text("x\ny")])));
    assert!(codes(&out).contains(&"field-unspellable".to_string()));
}

#[test]
fn c2_b_238_writes_a_paragraph_that_reads_like_a_leaf_line_escaped() {
    let tree = json!({"type": "document", "astVersion": "3.0", "children": [
        {"type": "paragraph", "children": [{"type": "text", "value": "::a[x]"}]},
    ]});
    let out = write(&tree);
    assert!(codes(&out).is_empty());
    let source = out["ok"]["output"].as_str().unwrap();
    assert_eq!(children(source)[0]["type"], "paragraph");
}

#[test]
fn c2_b_238_format_keeps_code_span_and_escaped_brackets() {
    for source in [
        "::a[[`x]`]\n",
        "::a[`[`]\n",
        "::a[[`x]`]{.c}\n",
        "- ::a[x [`]`]\n",
        "::a[x\\]]\n",
        "::a[\\[x]\n",
        "::a[[x]]\n",
        "::a[x\\]y\\[z]\n",
    ] {
        assert_eq!(format(source), source);
    }
    assert_eq!(
        format("{#v}\n::youtube[Launch *video*]{.wide v=dQw4w9WgXcQ}\n\n::embed[]\n"),
        "::youtube[Launch *video*]{#v .wide v=dQw4w9WgXcQ}\n\n::embed[]\n"
    );
}

#[test]
fn c2_b_238_a_leaf_source_form_writes_back_its_line() {
    let ext = json!([{"name": "t.leaf", "version": "1", "required": false, "slots": []}]);
    let strong = json!([
        {"type": "text", "value": "x "},
        {"type": "strong", "children": [{"type": "text", "value": "y"}]},
    ]);
    let hash = json!([{"type": "text", "value": "# hi"}]);
    for (body, line, label) in [
        ("x *y*", "::a[x *y*]{.wide}\n", strong),
        ("# hi", "::a[# hi]\n", hash),
    ] {
        let attrs = if line.contains(".wide") {
            json!({"classes": ["wide"]})
        } else {
            Value::Null
        };
        let mut node = json!({
            "type": "block_extension", "name": "t.leaf", "version": "1", "children": [],
            "fallback": [{"type": "leaf_extension", "name": "a", "children": label}],
            "source": {"form": "leaf", "name": "a", "body": body},
        });
        if !attrs.is_null() {
            node["attrs"] = attrs;
        }
        let tree =
            json!({"type": "document", "astVersion": "3.0", "extensions": ext, "children": [node]});
        let out = write(&tree);
        assert_eq!(out["ok"]["output"], line);
        assert!(codes(&out).is_empty(), "{out}");
    }
}

#[test]
fn c2_a_222_exports_the_label_as_a_paragraph() {
    let tree = api::parse("::a[x *y*]\n\n::b[]\n", &Options::default()).unwrap();
    let options = ExportOptions::default();
    assert_eq!(
        export::to_markdown(&tree, &options).unwrap().output,
        "x **y**\n"
    );
    assert_eq!(
        export::to_plain_text(&tree, &options).unwrap().output,
        "x y\n"
    );
    assert!(
        export::to_ansi(&tree, &options)
            .unwrap()
            .output
            .contains("x ")
    );
}

#[test]
fn lint_walks_the_label_inlines() {
    let out: Value = serde_json::from_str(&call(
        &json!({"call": "lint", "source": "::a[see [^n]]\n"}).to_string(),
    ))
    .unwrap();
    assert!(codes(&out).contains(&"unresolved-footnote".to_string()));
}

#[test]
fn a_label_nested_to_the_inline_cap_reads_back() {
    let source = format!("::a[{}x{}]\n", "{*".repeat(200), "*}".repeat(200));
    let tree = carve::tree_json(&source, &carve::options::Options::default());
    assert!(carve::reader::read_tree_json(&tree).is_ok());
}

#[test]
fn html_import_reads_an_ext_div_with_inline_content_as_a_leaf() {
    let import = |html: &str| -> Value {
        serde_json::from_str(&call(
            &json!({"call": "importDocument", "from": "html", "source": html}).to_string(),
        ))
        .unwrap()
    };
    let out = import("<div class=\"ext-a wide\">x <strong>y</strong></div>");
    assert_eq!(out["ok"]["source"], "::a[x *y*]{.wide}\n");
    assert_eq!(
        render(out["ok"]["source"].as_str().unwrap()),
        "<div class=\"ext-a wide\">x <strong>y</strong></div>"
    );
    let out = import("<div class=\"ext-a\"><p>x</p></div>");
    assert!(!out["ok"]["source"].as_str().unwrap().starts_with("::a["));
}

fn leaf_bundle() -> carve::api::extensions::Bundle {
    use carve::api::ast::{BlockExtension, LeafExtension, Node};
    use carve::api::extensions::{Bundle, Claim, Claimed, Form, HostFields, Matcher};
    use carve::api::{Extension, ExtensionDeclaration};
    let claimer = |claim: &Claim<'_>| -> Option<Claimed> {
        let Node::LeafExtension(leaf) = claim.node else {
            return None;
        };
        let mut core = LeafExtension::default();
        core.name = claim.name.into();
        core.children = leaf.children.clone();
        let mut ext = BlockExtension::default();
        ext.name = "test.leaf".into();
        ext.version = "1".into();
        ext.fallback = vec![Node::LeafExtension(Box::new(core))].into();
        (claim.form == Form::Leaf).then_some(Claimed::Block(ext))
    };
    {
        let mut value = Bundle::default();
        value.extensions = vec![{
            let mut value = Extension::new(carve::api::ExtensionDeclaration::new("", ""));
            value.declaration = {
                let mut value = ExtensionDeclaration::new("", "");
                value.name = "test.leaf".into();
                value.version = "1".into();
                value.required = false;
                value.slots = Vec::new();
                value
            };
            value.renderers = Vec::new();
            value.transform = None;
            value
        }];
        value.matchers = vec![{
            let mut value = Matcher::new("", Form::Div, "", Box::new(|_: &Claim<'_>| None));
            value.extension = "test.leaf".into();
            value.form = Form::Leaf;
            value.name = "a".into();
            value.claimer = Box::new(claimer);
            value
        }];
        value.host = HostFields::default();
        value
    }
}

#[test]
fn c2_b_238_a_leaf_matcher_claims_and_keeps_the_source_form() {
    let mut host = Carve::new();
    host.register(leaf_bundle()).unwrap();
    for (source, body) in [
        ("::a[x *y*]{.wide}\n", "x *y*"),
        ("::a[# hi]\n", "# hi"),
        ("::a[- item]\n", "- item"),
    ] {
        let tree = host.parse(source, &Options::default()).unwrap();
        let node: Value = serde_json::to_value(&tree.document().children[0]).unwrap();
        assert_eq!(node["type"], "block_extension");
        assert_eq!(
            node["source"],
            json!({"form": "leaf", "name": "a", "body": body})
        );
        let written = Carve::new()
            .write_with_diagnostics(&tree, &WriteOptions::default())
            .unwrap();
        assert_eq!(written.output, source);
        assert!(written.diagnostics.is_empty(), "{source}");
    }
}
