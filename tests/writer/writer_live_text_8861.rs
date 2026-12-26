//! C2-W-088: where the same letters stand before a lost node and a text that spells it, their order tells them apart
//! (carve#8861).
use crate::tree_losses::{FIELD, NODE, block, check, text};
use carve::api::{Carve, TreeReadOptions, WriteOptions, decode_tree};
use serde_json::{Value, json};

fn code(value: &str) -> Value {
    json!({"type": "code", "value": value})
}

fn raw(value: &str) -> Value {
    json!({"type": "raw_inline", "format": "html", "value": value})
}

fn with_onclick(mut node: Value, value: &str) -> Value {
    node["attrs"] = json!({"keyValues": [["onclick", value]]});
    node
}

/// The source of the document `blocks`.
fn write(blocks: &[Value]) -> String {
    let extensions = json!([{"name": "x.y", "version": "1", "required": false, "slots": []}]);
    let tree = json!({"type": "document", "astVersion": "3.0", "extensions": extensions, "children": blocks});
    let tree =
        decode_tree(&tree.to_string(), &TreeReadOptions::default()).expect("the tree is read");
    let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default());
    written.expect("the tree is written").source
}

fn paragraph(inlines: &[Value]) -> Value {
    block("paragraph", &json!(inlines))
}

#[test]
fn text_behind_the_letters_of_a_lost_raw_node_stays_text() {
    let blocks = [
        paragraph(&[code("q"), raw("<script>alert(1)</script>")]),
        paragraph(&[code("<script>"), code("alert(1)</script>"), text("{=html}")]),
    ];
    let source =
        "`q``<script>alert(1)</script>`\\{=html}\n\n`<script>alert(1)</script>`\\{=html}\n";
    check(&blocks, source, &[(NODE, "/0/0"), (NODE, "/1/1")]).expect("the tree is written");
}

#[test]
fn text_behind_the_letters_of_a_lost_attribute_stays_text() {
    let blocks = [
        paragraph(&[with_onclick(text("click here now"), "y")]),
        paragraph(&[
            text("click here "),
            code("no"),
            code("w"),
            text("{onclick=y}"),
        ]),
    ];
    let source = "click here now\n\nclick here `now`\\{onclick=y}\n";
    check(&blocks, source, &[(FIELD, "/0/0/attrs"), (NODE, "/1/2")]).expect("the tree is written");
}

#[test]
fn a_raw_node_beside_its_twin_stays_in_either_order() {
    let lost = paragraph(&[with_onclick(text("x"), "z")]);
    let spelled = [code("a"), code("b"), text("{=html}")];
    let first = [&[raw("ab"), text(" ")], &spelled[..]].concat();
    let source = "x\n\n`ab`{=html} `ab`\\{=html}\n";
    let losses = [(FIELD, "/0/0/attrs"), (NODE, "/1/3")];
    check(&[lost.clone(), paragraph(&first)], source, &losses).expect("the tree is written");

    let raw_behind = [&spelled[..], &[text(" "), raw("ab")]].concat();
    let source = "x\n\n`ab`\\{=html} `ab`{=html}\n";
    let losses = [(FIELD, "/0/0/attrs"), (NODE, "/1/1")];
    check(&[lost, paragraph(&raw_behind)], source, &losses).expect("the tree is written");
}

#[test]
fn an_attribute_stays_beside_a_text_that_spells_it() {
    let twins = [
        with_onclick(code("a"), "y"),
        text(" "),
        code("a"),
        text("{onclick=y}"),
    ];
    let blocks = [
        paragraph(&[with_onclick(text("a"), "y")]),
        paragraph(&twins),
    ];
    let source = "a\n\n`a`{onclick=y} `a`\\{onclick=y}\n";
    check(&blocks, source, &[(FIELD, "/0/0/attrs")]).expect("the tree is written");
}

#[test]
fn joined_attributes_stay_apart_from_a_text_behind_them() {
    let classed = |mut node: Value, name: &str| {
        node["attrs"] = json!({"classes": [name]});
        node
    };
    let lost = paragraph(&[classed(text("z"), "x")]);
    let spelled = [code("a"), classed(code("b"), "k"), text("{.x}")];
    let source = "z\n\n`ab`{.k}\\{.x}\n";
    let written = write(&[lost.clone(), paragraph(&spelled)]);
    assert_eq!(written, source);
    let spelled = [
        classed(text("abc"), "k"),
        code("!"),
        code("?"),
        text("{.x}"),
    ];
    let written = write(&[lost, paragraph(&spelled)]);
    assert_eq!(written, "z\n\nabc`!?`\\{.x}\n");
}

#[test]
fn a_lost_title_moves_no_text_or_node_behind_it() {
    let title = json!([text("a\nb"), with_onclick(code("c"), "z")]);
    let children = json!([paragraph(&[with_onclick(code("d"), "y")])]);
    let blocks = [
        json!({"type": "div", "title": title, "children": children}),
        paragraph(&[code("d"), code("e"), text("{onclick=y}")]),
        paragraph(&[with_onclick(code("d"), "y")]),
    ];
    let source = ":::\n`d`{onclick=y}\n:::\n\n`de`\\{onclick=y}\n\n`d`{onclick=y}\n";
    assert_eq!(write(&blocks), source);

    let title = json!([text("abcdefgh{=html}\n")]);
    let children = json!([paragraph(&[text("intro")])]);
    let div = json!({"type": "div", "title": title, "children": children});
    let written = write(&[div, paragraph(&[raw("abcdefgh")])]);
    assert_eq!(written, ":::\nintro\n:::\n\n`abcdefgh`{=html}\n");
}

fn classed(mut node: Value) -> Value {
    node["attrs"] = json!({"classes": ["x"]});
    node
}

/// A paragraph whose class is lost.
fn lost() -> Value {
    paragraph(&[classed(text("xyz"))])
}

fn div(title: &str, inlines: &[Value]) -> Value {
    json!({"type": "div", "title": [text(title)], "children": [paragraph(inlines)]})
}

#[test]
fn a_lost_title_is_told_from_another_one_with_the_same_letters() {
    let intro = [text("intro")];
    let blocks = [
        div("abcdefgh{=html}\n", &intro),
        paragraph(&[raw("abcdefgh")]),
        div("abcdefgh", &intro),
    ];
    let source = ":::\nintro\n:::\n\n`abcdefgh`{=html}\n\n::: \"abcdefgh\"\nintro\n:::\n";
    assert_eq!(write(&blocks), source);

    let image = json!({"type": "image", "src": "u", "alt": "b"});
    let blocks = [
        paragraph(&[text("![a](u)")]),
        div("t\nt", &[image, text("![c](u)")]),
    ];
    let source = "!\\[a](u)\n\n:::\n![b](u)!\\[c](u)\n:::\n";
    assert_eq!(write(&blocks), source);
}

#[test]
fn a_run_of_texts_goes_on_behind_a_node_that_shows_nothing() {
    let empty = block("emphasis", &json!([]));
    let split = paragraph(&[text("hey\n\n"), empty.clone(), text("{.x}\nyo")]);
    assert!(write(&[lost(), split]).contains("\\{.x}"));
    let split = paragraph(&[text("<b>\n\n{.x}\nyo")]);
    assert!(write(&[lost(), split]).contains("\\{.x}"));

    let first = paragraph(&[code("q"), raw("ab")]);
    let split = paragraph(&[code("a"), code("b"), text(""), empty, text("{=html}")]);
    assert!(write(&[first, split]).ends_with("`ab`\\{=html}\n"));
}

#[test]
fn an_attribute_stays_on_a_node_without_letters() {
    let twins = [classed(text("a")), text(" {.x} "), classed(code("!"))];
    assert!(write(&[paragraph(&twins)]).contains("`!`{.x}"));
    let spelled = [code("!"), code("?"), text("{.x}{.x}")];
    assert!(write(&[lost(), paragraph(&spelled)]).starts_with("xyz\n\n`!?`\\{.x}"));

    let node = json!({"type": "emphasis", "attrs": {"id": "i"}, "children": [text("b")]});
    let source = write(&[paragraph(&[text("\nabc"), node, text("{#i}")])]);
    assert!(source.contains("{/b/}{#i}"), "{source}");
}

#[test]
fn copied_and_flattened_slots_keep_their_meaning() {
    let fallback = json!([code("a"), code("b"), text("{.x}")]);
    let extension = json!({"type": "inline_extension", "name": "x.y", "version": "1",
        "props": {"k": "v"}, "children": [], "fallback": fallback});
    let source = write(&[lost(), paragraph(&[extension])]);
    assert_eq!(source, "xyz\n\n`ab`\\{.x}\n");

    let children = json!([{"type": "citation", "key": "a", "namespace": "citation"}]);
    let citation = json!({"type": "citation_group", "raw": "[link](u)", "children": children});
    let source = write(&[lost(), paragraph(&[citation])]);
    assert_eq!(source, "xyz\n\n[link](u)\n");
}

#[test]
fn equal_paragraphs_are_matched() {
    let twins = [
        with_onclick(text("click here now"), "y"),
        text(" click here "),
        code("no"),
        code("w"),
        text("{onclick=y}"),
    ];
    let mut blocks = vec![paragraph(&[with_onclick(text("gone"), "y")])];
    blocks.resize(10, paragraph(&twins));
    let twin = "\nclick here now click here `now`\\{onclick=y}\n";
    assert_eq!(write(&blocks), format!("gone\n{}", twin.repeat(9)));
}
