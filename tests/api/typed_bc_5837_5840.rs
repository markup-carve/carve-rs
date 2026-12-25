use carve::api::{
    self, AnnotationEndpoint, AnnotationRange, AnnotationRanges, JsonPatch, JsonPayload,
    PatchOperation, TreeReadOptions,
};
use serde_json::json;

#[test]
fn typed_annotations_keep_the_c2_a_203_wire_form_and_reader_checks() {
    let annotations = AnnotationRanges::new(vec![AnnotationRange::new(
        "note",
        AnnotationEndpoint::new("/children/0", 0),
        AnnotationEndpoint::new("/children/0", 1),
    )]);
    assert_eq!(
        annotations.to_value(),
        json!({"ranges":[{"id":"note","start":{"path":"/children/0","offset":0},
            "end":{"path":"/children/0","offset":1}}]})
    );
    let tree = api::parse("a", &api::ParseOptions::default()).unwrap();
    let mut read = TreeReadOptions::default();
    read.annotations = Some(&annotations);
    api::validate_tree(&tree, &read).unwrap();

    let mut invalid = annotations.clone();
    invalid.ranges[0].end.offset = 2;
    let mut read = TreeReadOptions::default();
    read.annotations = Some(&invalid);
    assert_eq!(
        api::validate_tree(&tree, &read).unwrap_err().path(),
        Some("/ranges/0/end/offset")
    );
}

#[test]
fn typed_patch_operations_keep_rfc_6902_json() {
    let patch = JsonPatch::from(vec![
        PatchOperation::Test {
            path: "/type".into(),
            value: JsonPayload::from_value(json!("document")),
        },
        PatchOperation::Add {
            path: "/data".into(),
            value: JsonPayload::from_value(json!({"x.note": {"enabled": true}})),
        },
    ]);
    assert_eq!(patch.operations().len(), 2);
    assert_eq!(
        patch.as_value(),
        &json!([
            {"op":"test","path":"/type","value":"document"},
            {"op":"add","path":"/data","value":{"x.note":{"enabled":true}}}
        ])
    );
    assert_eq!(JsonPatch::from_json(&patch.to_json()).unwrap(), patch);
}

#[test]
fn malformed_wire_patch_points_at_the_field() {
    let missing = JsonPatch::from_value(json!([{"op":"add","path":"/data"}])).unwrap_err();
    assert_eq!(missing.path(), Some("/0/value"));
    let path = JsonPatch::from_value(json!([{"op":"remove","path":42}])).unwrap_err();
    assert_eq!(path.path(), Some("/0/path"));
}

#[test]
fn tree_calls_ignore_annotations_when_the_call_does_not_read_them() {
    let tree = json!({"astVersion":"3.0","children":[],"type":"document"});
    let response: serde_json::Value = serde_json::from_str(&api::json::call(
        &json!({
            "call":"encodeTree", "tree":tree, "annotations":{"ranges":42}
        })
        .to_string(),
    ))
    .unwrap();
    assert!(response.get("ok").is_some(), "{response}");
}

#[test]
fn reversible_patch_keeps_its_error_for_a_non_list() {
    let response: serde_json::Value = serde_json::from_str(&api::json::call(
        &json!({
            "call":"applyReversibleTreePatch",
            "tree":{"astVersion":"3.0","children":[],"type":"document"},
            "direction":"forward",
            "patch":{"version":2,"beforeFingerprint":"x","afterFingerprint":"y",
                "forward":{},"inverse":[]}
        })
        .to_string(),
    ))
    .unwrap();
    assert_eq!(response["error"]["name"], "CarveReversiblePatchError");
    assert_eq!(response["error"]["path"], "/forward");
    assert_eq!(response["error"]["reason"], "invalid-patch");
}

#[test]
fn opaque_payloads_keep_deep_values_without_recursive_clone_or_drop() {
    let mut nested = json!(0);
    for _ in 0..8_000 {
        nested = serde_json::Value::Array(vec![nested]);
    }
    let mut patch_operation = serde_json::Map::new();
    patch_operation.insert("op".into(), json!("add"));
    patch_operation.insert("path".into(), json!("/data"));
    patch_operation.insert("value".into(), nested);
    let patch = JsonPatch::from_value(serde_json::Value::Array(vec![serde_json::Value::Object(
        patch_operation,
    )]))
    .unwrap();
    assert_eq!(patch.clone().operations().len(), 1);

    let mut nested = json!(0);
    for _ in 0..8_000 {
        nested = serde_json::Value::Array(vec![nested]);
    }
    let mut data = serde_json::Map::new();
    data.insert("x.note".into(), nested);
    let mut range = serde_json::Map::new();
    range.insert("id".into(), json!("note"));
    range.insert("start".into(), json!({"path":"/children/0","offset":0}));
    range.insert("end".into(), json!({"path":"/children/0","offset":1}));
    range.insert("data".into(), serde_json::Value::Object(data));
    let mut sidecar_value = serde_json::Map::new();
    sidecar_value.insert(
        "ranges".into(),
        serde_json::Value::Array(vec![serde_json::Value::Object(range)]),
    );
    let sidecar = AnnotationRanges::from_value(serde_json::Value::Object(sidecar_value)).unwrap();
    let wire = sidecar.clone().to_value();
    std::mem::forget(wire);
}
