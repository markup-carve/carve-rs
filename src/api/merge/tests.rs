//! Merge traversal and conflict classification regressions.

use super::{duplicate_identity, surviving_node_path, walk_nodes};

#[test]
fn node_walk_reaches_extension_slots_and_metadata_but_not_free_data() {
    let mut tree = serde_json::json!({"type":"document",
        "metadata":{"abstract":[{"type":"paragraph","pos":{"startOffset":2},"children":[]}],
            "fields":{"deep":{"kind":"inlines","value":[{"type":"text","value":"x","pos":{"startOffset":3}}]}}},
        "children":[{
        "type":"block_extension",
        "slots":{"body":[{"type":"paragraph","pos":{"startOffset":1},"children":[]}]},
        "data":{"ex.opaque":{"pos":"keep"}}
    }]});
    walk_nodes(&mut tree, |node| {
        node.remove("pos");
    });
    assert!(tree.pointer("/children/0/slots/body/0/pos").is_none());
    assert!(tree.pointer("/metadata/abstract/0/pos").is_none());
    assert!(tree.pointer("/metadata/fields/deep/value/0/pos").is_none());
    assert_eq!(
        tree.pointer("/children/0/data/ex.opaque/pos"),
        Some(&serde_json::json!("keep"))
    );
}

#[test]
fn side_paths_follow_extension_slots() {
    let base = serde_json::json!({"type":"document","children":[{
        "type":"block_extension","slots":{"body":[{"type":"paragraph",
            "children":[{"type":"text","value":"a"}]}]}
    }]});
    let side = serde_json::json!({"type":"document","children":[{
        "type":"block_extension","slots":{"body":[{"type":"paragraph",
            "children":[{"type":"text","value":"b"}]}]}
    }]});
    assert_eq!(
        surviving_node_path(&base, &side, "/children/0/slots/body/0/children/0/value"),
        Some("/children/0/slots/body/0/children/0".into())
    );
}

#[test]
fn duplicate_identities_across_parents_are_detected() {
    let mut tree = serde_json::json!({"type":"document","children":[
        {"type":"paragraph","data":{"carve.identity":{"id":"shared"}}},
        {"type":"block_quote","children":[{"type":"paragraph",
            "data":{"carve.identity":{"id":"shared"}}}]}
    ]});
    assert!(duplicate_identity(&mut tree));
}
