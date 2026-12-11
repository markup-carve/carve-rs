use carve::api::{
    self, AnnotationEndpoint, AnnotationRange, AnnotationRanges, JsonPatch, JsonPayload,
    PatchOperation, TreeReadOptions,
};
use serde_json::json;

#[test]
fn typed_annotations_keep_the_c2_a_203_wire_form_and_reader_checks() {
    let annotations = AnnotationRanges {
        ranges: vec![AnnotationRange {
            id: "note".into(),
            start: AnnotationEndpoint {
                path: "/children/0".into(),
                offset: 0,
            },
            end: AnnotationEndpoint {
                path: "/children/0".into(),
                offset: 1,
            },
            data: None,
        }],
    };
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
