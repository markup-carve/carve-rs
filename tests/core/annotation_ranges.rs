use carve::api::{self, TreeReadOptions};
use serde_json::json;

#[test]
fn public_tree_calls_check_optional_annotation_ranges() {
    let tree = json!({"type":"document","astVersion":"3.0","extensions":[
        {"name":"carve.annotation","version":"1","required":false,"slots":[]}],
        "children":[{"type":"paragraph","children":[{"type":"text","value":"a"}],
            "data":{"carve.annotation":{"ids":["note"]}}}]});
    let ranges = json!({"ranges":[{"id":"note","start":{"path":"/children/0","offset":0},
        "end":{"path":"/children/0","offset":1}}]});
    let ranges = api::AnnotationRanges::from_value(ranges.clone()).unwrap();
    let text = tree.to_string();
    let decoded = api::decode_tree(&text, &{
        let mut value = TreeReadOptions::default();
        value.annotations = Some(&ranges);
        value
    })
    .unwrap();
    api::validate_tree(&decoded, &{
        let mut value = TreeReadOptions::default();
        value.annotations = Some(&ranges);
        value
    })
    .unwrap();
    api::decode_tree(&text, &api::TreeReadOptions::default()).unwrap();
    api::validate_tree(&decoded, &api::TreeReadOptions::default()).unwrap();

    let duplicate = api::AnnotationRanges::from_value(json!({"ranges":[
        ranges.to_value()["ranges"][0], ranges.to_value()["ranges"][0]
    ]}))
    .unwrap();
    let err = api::decode_tree(&text, &{
        let mut value = TreeReadOptions::default();
        value.annotations = Some(&duplicate);
        value
    })
    .unwrap_err();
    assert!(err.to_string().contains("/ranges/1/id"), "{err}");
    let err = api::validate_tree(&decoded, &{
        let mut value = TreeReadOptions::default();
        value.annotations = Some(&duplicate);
        value
    })
    .unwrap_err();
    assert!(err.to_string().contains("/ranges/1/id"), "{err}");
}

#[test]
fn sidecar_preserves_deep_tree_reader_depth() {
    let mut child = json!({"type":"paragraph","children":[{"type":"text","value":"a"}]});
    for _ in 0..130 {
        child = json!({"type":"block_quote","children":[child]});
    }
    let tree = json!({"type":"document","astVersion":"3.0","children":[child]});
    let text = tree.to_string();
    let empty = api::AnnotationRanges::default();
    api::decode_tree(&text, &api::TreeReadOptions::default()).unwrap();
    let decoded = api::decode_tree(&text, &{
        let mut value = TreeReadOptions::default();
        value.annotations = Some(&empty);
        value
    })
    .unwrap();
    api::validate_tree(&decoded, &{
        let mut value = TreeReadOptions::default();
        value.annotations = Some(&empty);
        value
    })
    .unwrap();
}
