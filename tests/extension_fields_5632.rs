//! carve-rs#5632 A01: the typed `slots`, `source`, `payload` and `props` of
//! an extension node read and write the same JSON as before.

use carve::api::ast::{Children, ExtensionForm, ExtensionSlots, Node};
use carve::api::{self, TreeReadOptions};
use serde_json::{Value, json};

fn tree_json() -> Value {
    json!({
        "type": "document", "astVersion": "3.0",
        "extensions": [{"name": "ex.box", "version": "1", "required": false, "slots": ["title", "body"]}],
        "children": [{
            "type": "block_extension", "name": "ex.box", "version": "1",
            "children": [], "fallback": [],
            "props": {"tone": "warm", "level": 2},
            "payload": [{"format": "text/plain", "value": "raw"}],
            "slots": {
                "title": [{"type": "text", "value": "T"}],
                "body": [{"type": "paragraph", "children": [{"type": "text", "value": "B"}]}]
            },
            "source": {"form": "div", "name": "box", "body": "B\n", "title": "T"}
        }]
    })
}

#[test]
fn typed_fields_read_and_write_the_same_json() -> Result<(), Box<dyn std::error::Error>> {
    let input = tree_json();
    let tree = api::decode_tree(&input.to_string(), &TreeReadOptions::default())?;
    let Some(Node::BlockExtension(ext)) = tree.document().children.first() else {
        return Err("no extension node".into());
    };
    let names: Vec<&str> = ext.slots.iter().flat_map(ExtensionSlots::names).collect();
    assert_eq!(names, ["body", "title"]);
    assert!(matches!(
        ext.slot("title").map(|s| &s[..]),
        Some([Node::Text(_)])
    ));
    let source = ext.source.as_ref().ok_or("no source")?;
    assert_eq!(source.form, ExtensionForm::Div);
    assert_eq!(source.title.as_deref(), Some("T"));
    let payload = ext.payload.as_deref().ok_or("no payload")?;
    assert_eq!(
        payload.first().map(|p| p.format.as_str()),
        Some("text/plain")
    );
    assert_eq!(
        ext.props.as_ref().and_then(|p| p.get("level")),
        Some(&json!(2))
    );
    let out: Value = serde_json::from_str(&api::encode_tree(&tree))?;
    assert_eq!(out["children"][0], input["children"][0]);
    Ok(())
}

#[test]
fn slots_stay_sorted_and_unique() {
    let mut slots = ExtensionSlots::new();
    slots.insert("title", Children::new());
    slots.insert("body", Children::new());
    let replaced = slots.insert("title", vec![Node::Text(Box::default())]);
    assert_eq!(replaced.map(|c| c.len()), Some(0));
    assert_eq!(slots.names().collect::<Vec<_>>(), ["body", "title"]);
    for slot in slots.iter_mut() {
        slot.nodes.clear();
    }
    assert_eq!(slots.get("title").map(|c| c.len()), Some(0));
    assert_eq!(slots.remove("body").map(|c| c.len()), Some(0));
    assert_eq!(slots.len(), 1);
}
