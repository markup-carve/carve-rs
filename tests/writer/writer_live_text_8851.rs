//! C2-W-088: a lost node, a copied source or a lost line feed never lets a text read back as markup (carve#8851).
use crate::tree_losses::{FIELD, NODE, block, check, text};
use serde_json::{Value, json};

fn code(value: &str) -> Value {
    json!({"type": "code", "value": value})
}

fn paragraph(inlines: &[Value]) -> Value {
    block("paragraph", &json!(inlines))
}

#[test]
fn text_that_spells_a_lost_raw_node_stays_text() {
    let raw = json!({"type": "raw_inline", "format": "html", "value": "a<b>"});
    let blocks = [
        paragraph(&[code("q"), raw]),
        paragraph(&[code("a"), code("<b>"), text("{=html}")]),
    ];
    let source = "`q``a<b>`\\{=html}\n\n`a<b>`\\{=html}\n";
    check(&blocks, source, &[(NODE, "/0/0"), (NODE, "/1/1")]).expect("the tree is written");
}

#[test]
fn text_that_spells_a_lost_attribute_stays_text() {
    let marked = json!({"type": "text", "value": "x", "attrs": {"keyValues": [["onclick", "y"]]}});
    let blocks = [
        paragraph(&[marked]),
        paragraph(&[code("a"), code("b"), text("{onclick=y}")]),
    ];
    let source = "x\n\n`ab`\\{onclick=y}\n";
    check(&blocks, source, &[(FIELD, "/0/0/attrs"), (NODE, "/1/1")]).expect("the tree is written");
}

#[test]
fn joined_code_stays_code_where_a_text_spells_it() {
    let joined = paragraph(&[code("a"), code("b")]);
    let blocks = [paragraph(&[text("`ab`")]), joined];
    check(&blocks, "\\`ab\\`\n\n`ab`\n", &[(NODE, "/1/1")]).expect("the tree is written");
}

#[test]
fn the_text_before_a_link_takes_the_backslash() {
    let link = json!({"type": "link", "href": "u", "children": [text("q")]});
    let blocks = [paragraph(&[code("a"), code("b"), text(":n"), link])];
    check(&blocks, "`ab`\\:n[q](u)\n", &[(NODE, "/0/1")]).expect("the tree is written");
}

#[test]
fn a_copied_source_stays_as_it_is() {
    let citation = json!({"type": "citation", "key": "a", "namespace": "citation"});
    let group = json!({"type": "citation_group", "raw": "[@a]", "children": [citation]});
    let blocks = [paragraph(&[group, text("(u)")])];
    check(&blocks, "[@a]\\(u)\n", &[(NODE, "/0/0")]).expect("the tree is written");
}

#[test]
fn a_text_that_lost_its_first_line_feed_keeps_its_escapes() {
    for (value, source, code, path) in [
        ("\n*h*", "\n\\*h*\n", FIELD, "/0/0/value"),
        ("\n@h", "\n\\@h\n", FIELD, "/0/0/value"),
        ("\n- h", "\n\n\\- h\n", NODE, "/0/0"),
        ("\n= h", "\n\n\\= h\n", NODE, "/0/0"),
        ("\n> h", "\n\n\\> h\n", NODE, "/0/0"),
    ] {
        check(&[paragraph(&[text(value)])], source, &[(code, path)]).expect("the tree is written");
    }
}
