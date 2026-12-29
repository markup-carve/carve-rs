//! C2-W-117: a name that a copied source gives does not hide the loss of an equal one of the tree (carve#8974).
use crate::tree_losses::{NODE, block, check, text};
use serde_json::{Value, json};

fn paragraph(inlines: &[Value]) -> Value {
    block("paragraph", &json!(inlines))
}

fn mention() -> Value {
    json!({"type": "mention", "kind": "user", "target": "bob"})
}

fn tag() -> Value {
    json!({"type": "tag", "name": "t"})
}

/// A citation group that does not read back as one.
fn citation(raw: &str) -> Value {
    let citation = json!({"type": "citation", "key": "k", "namespace": "citation"});
    json!({"type": "citation_group", "raw": raw, "children": [citation]})
}

fn sourced(body: &str) -> Value {
    json!({"type": "inline_extension", "name": "x.y", "version": "1", "children": [],
        "fallback": [text("q")], "source": {"form": "inline", "name": "wiki", "body": body}})
}

/// The parse takes the letters of most of the second paragraphs out of the text.
#[test]
fn a_name_in_a_copied_source_does_not_hide_a_lost_one() {
    let lost = (NODE, "/0/2");
    for (copied, name, written, losses) in [
        (
            citation("[@bob]"),
            mention(),
            "[@bob] x@bob",
            vec![(NODE, "/0/0"), lost],
        ),
        (
            citation("[@k #t]"),
            tag(),
            "[@k #t] x#t",
            vec![(NODE, "/0/0"), lost],
        ),
        (sourced("@bob"), mention(), ":wiki[@bob] x@bob", vec![lost]),
    ] {
        for (behind, place) in [
            ("[z]: q", "/1/0/0"),
            ("1. q", "/1/0/0"),
            ("[^1]: q", "/1/0/0"),
            ("q", "/1/0"),
        ] {
            let blocks = [
                paragraph(&[copied.clone(), text(" x"), name.clone()]),
                paragraph(&[citation(behind)]),
            ];
            let losses = [losses.clone(), vec![(NODE, place)]].concat();
            check(&blocks, &format!("{written}\n\n{behind}\n"), &losses)
                .expect("the tree is written");
        }
    }
}

/// Each name of the tree that stands is found, though one of a copied source stands beside it.
#[test]
fn a_name_beside_a_copied_one_is_not_reported() {
    let blocks = [
        paragraph(&[
            citation("[@bob]"),
            text(" "),
            mention(),
            text(" x"),
            mention(),
        ]),
        paragraph(&[citation("[z]: q")]),
        paragraph(&[mention()]),
    ];
    let losses = [(NODE, "/0/0"), (NODE, "/0/4"), (NODE, "/1/0/0")];
    check(&blocks, "[@bob] @bob x@bob\n\n[z]: q\n\n@bob\n", &losses).expect("the tree is written");
}

/// The writer leaves the `@bob` of the third text without its backslash.
#[test]
fn a_name_in_a_text_does_not_hide_a_lost_one() {
    let blocks = [paragraph(&[
        citation("a. q"),
        text(" b "),
        text("a @bob b"),
        mention(),
        text("a @bob b"),
    ])];
    let losses = [(NODE, "/0/0/0"), (NODE, "/0/3")];
    check(&blocks, "a. q b a @bob b@boba \\@bob b\n", &losses).expect("the tree is written");
}
