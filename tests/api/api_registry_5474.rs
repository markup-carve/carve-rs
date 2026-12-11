use carve::api::{self, PatchOptions, TreeReadOptions, extension::ExtensionDeclaration};
use serde_json::json;

fn declarations() -> [ExtensionDeclaration; 1] {
    let mut custom = ExtensionDeclaration::new("example.widget", "1");
    custom.required = true;
    custom.slots = vec!["body".into()];
    [custom]
}

#[test]
fn required_custom_extension_uses_the_caller_registry() {
    let source = json!({
        "type": "document",
        "astVersion": "3.0",
        "children": [],
        "extensions": [{
            "name": "example.widget", "version": "1", "required": true,
            "slots": ["body"]
        }]
    })
    .to_string();
    let registered = declarations();
    let mut options = TreeReadOptions::default();
    options.extensions = &registered;
    assert!(api::decode_tree(&source, &api::TreeReadOptions::default()).is_err());
    let tree = api::decode_tree(&source, &options).expect("registered tree");
    assert!(api::validate_tree(&tree, &api::TreeReadOptions::default()).is_err());
    api::validate_tree(&tree, &options).expect("registered tree validates");

    let wrong = [ExtensionDeclaration::new("example.widget", "2")];
    let mut options = TreeReadOptions::default();
    options.extensions = &wrong;
    assert!(api::decode_tree(&source, &options).is_err());
}

#[test]
fn patch_reads_its_result_with_the_same_registry() {
    let initial = api::decode_tree(
        r#"{"type":"document","astVersion":"3.0","children":[]}"#,
        &api::TreeReadOptions::default(),
    )
    .expect("empty document");
    let patch = api::JsonPatch::from_value(serde_json::Value::Array(vec![json!({
        "op": "add", "path": "/extensions", "value": [{
            "name": "example.widget", "version": "1", "required": true,
            "slots": ["body"]
        }]
    })]))
    .unwrap();
    assert!(api::apply_patch(&initial, &patch, &api::PatchOptions::default()).is_err());
    let registered = declarations();
    let mut options = PatchOptions::default();
    options.read.extensions = &registered;
    let result = api::apply_patch(&initial, &patch, &options).expect("registered result");
    assert_eq!(
        api::encode_tree(&result),
        r#"{"astVersion":"3.0","children":[],"extensions":[{"name":"example.widget","required":true,"slots":["body"],"version":"1"}],"type":"document"}"#
    );
}

#[test]
fn registry_cases_cover_names_versions_and_slot_orders() {
    let initial = api::parse("", &api::ParseOptions::default()).expect("empty document");
    for index in 0..1_000 {
        let name = format!("example.widget{index}");
        let version = (index % 10 + 1).to_string();
        let slots = match index % 4 {
            0 => vec![],
            1 => vec!["body".to_string()],
            2 => vec!["title".to_string(), "body".to_string()],
            _ => vec!["body".to_string(), "title".to_string()],
        };
        let mut declaration = ExtensionDeclaration::new(&name, &version);
        declaration.required = true;
        declaration.slots = slots.clone();
        let registered = [declaration];
        let value = json!({
            "name": name, "version": version,
            "required": true, "slots": slots
        });
        let tree = json!({
            "type": "document", "astVersion": "3.0",
            "children": [], "extensions": [value]
        });
        let mut read = TreeReadOptions::default();
        read.extensions = &registered;
        assert!(
            api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default()).is_err(),
            "case {index}"
        );
        api::decode_tree(&tree.to_string(), &read).expect("registered declaration");
        let patch = api::JsonPatch::from_value(serde_json::Value::Array(vec![
            json!({"op":"add", "path":"/extensions", "value": [value]}),
        ]))
        .unwrap();
        let mut options = PatchOptions::default();
        options.read = read;
        api::apply_patch(&initial, &patch, &options).expect("registered patch");
    }
}

#[test]
fn registered_declarations_also_cover_annotation_sidecars() {
    let registered = declarations();
    let annotations = api::AnnotationRanges::default();
    let source = json!({
        "type": "document", "astVersion": "3.0", "children": [],
        "extensions": [{
            "name": "example.widget", "version": "1", "required": true,
            "slots": ["body"]
        }]
    });
    let mut read = TreeReadOptions::default();
    read.extensions = &registered;
    read.annotations = Some(&annotations);
    let tree = api::decode_tree(&source.to_string(), &read).expect("registered tree with sidecar");
    api::validate_tree(&tree, &read).expect("registered tree and sidecar validate");

    let initial = api::parse("", &api::ParseOptions::default()).expect("empty document");
    let patch = api::JsonPatch::from_value(serde_json::Value::Array(vec![
        json!({"op":"add", "path":"/extensions", "value":source["extensions"]}),
    ]))
    .unwrap();
    let mut options = PatchOptions::default();
    options.read = read;
    api::apply_patch(&initial, &patch, &options).expect("registered patched sidecar");
}
