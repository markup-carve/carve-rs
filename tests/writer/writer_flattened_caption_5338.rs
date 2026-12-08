//! carve-rs#5338, C2-W-117: each block flattened into a caption is reported at its node.

use carve::api::{self, Carve, WriteOptions};
use serde_json::{Value, json};

fn written(blocks: &Value) -> (String, Vec<String>) {
    let tree = json!({"type": "document", "astVersion": "3.0", "children": [{
        "type": "paragraph", "role": "image",
        "children": [{"type": "image", "src": "i", "alt": "x"}],
        "caption": {"type": "caption", "children": blocks},
    }]});
    let tree = api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default()).unwrap();
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    let at = "/children/0/caption";
    let losses = result
        .diagnostics
        .iter()
        .map(|entry| {
            assert_eq!(entry.code, "structure-unspellable");
            let path = entry.path.as_deref().unwrap_or("");
            path.strip_prefix(at).unwrap_or(path).to_string()
        })
        .collect();
    (result.output, losses)
}

fn paragraph(text: &str) -> Value {
    json!({"type": "paragraph", "children": [{"type": "text", "value": text}]})
}

fn list(text: &str) -> Value {
    json!({"type": "list", "marker": {"kind": "bullet", "char": "-"}, "spacing": "tight",
        "children": [{"type": "list_item", "children": [paragraph(text)]}]})
}

fn holding(kind: &str, blocks: &[Value]) -> Value {
    json!({"type": kind, "children": blocks})
}

#[test]
fn a_block_beside_a_paragraph_is_reported_itself() {
    assert_eq!(
        written(&json!([paragraph("First"), list("Second")])),
        (
            "![x](i)\n^ First Second\n".into(),
            vec![
                String::new(),
                "/children/1".into(),
                "/children/1/children/0".into(),
                "/children/1/children/0/children/0".into(),
            ]
        )
    );
    for kind in ["block_quote", "div"] {
        assert_eq!(
            written(&json!([
                paragraph("First"),
                holding(kind, &[paragraph("Second")])
            ]))
            .1,
            ["", "/children/1", "/children/1/children/0"],
            "{kind}"
        );
    }
    let heading =
        json!({"type": "heading", "level": 2, "children": [{"type": "text", "value": "H"}]});
    assert_eq!(
        written(&json!([heading, paragraph("P")])).1,
        ["", "/children/0"]
    );
}

#[test]
fn the_paragraph_of_a_sole_block_survives() {
    assert_eq!(
        written(&json!([list("Only")])).1,
        ["/children/0", "/children/0/children/0"]
    );
    for text in ["y", "x!", "a b, c"] {
        assert_eq!(
            written(&json!([holding("div", &[paragraph(text)])])).1,
            ["/children/0"],
            "{text}"
        );
    }
}

#[test]
fn a_paragraph_that_does_not_read_back_stays_reported() {
    let two = holding("div", &[paragraph("x"), paragraph("y")]);
    assert_eq!(
        written(&json!([two])).1,
        [
            "/children/0",
            "/children/0/children/0",
            "/children/0/children/1"
        ]
    );
    let mut named = paragraph("y");
    named["attrs"] = json!({"id": "a"});
    assert_eq!(
        written(&json!([holding("div", &[named])])).1,
        ["/children/0", "/children/0/children/0"]
    );
}
