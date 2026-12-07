use carve::api::{self, MigrateOptions, Options, WriteOptions};
use serde_json::{Value, json};

fn original() -> Value {
    json!({"type":"document","astVersion":"2.0",
        "extensions":[{"name":"carve.identity","version":"1","required":false,"slots":[]}],
        "children":[{"type":"paragraph","data":{"carve.identity":{"id":"p-17"}},
            "children":[{"type":"text","value":"First."}]}]})
}

#[test]
fn migrates_identity_to_core_id_and_is_idempotent() {
    let input = original();
    let result = api::migrate_tree(&input, &MigrateOptions::default()).unwrap();
    let output: Value = serde_json::from_str(&api::encode_tree(&result.tree)).unwrap();
    assert_eq!(
        output,
        json!({"type":"document","astVersion":"3.0","children":[
            {"type":"paragraph","id":"p-17","children":[{"type":"text","value":"First."}]}
        ]})
    );
    assert!(result.diagnostics.is_empty());
    let repeated = api::migrate_tree(&output, &MigrateOptions::default()).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&api::encode_tree(&repeated.tree)).unwrap(),
        output
    );
    assert!(repeated.diagnostics.is_empty());
}

#[test]
fn strict_reader_and_distinct_authored_id() {
    assert!(api::decode_tree(&original().to_string()).is_err());
    let parsed = api::parse("First.\n", &Options::default()).unwrap();
    let value: Value = serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
    assert_eq!(value["astVersion"], "3.0");
    assert!(value["children"][0].get("id").is_none());
    let mut supplied = value;
    supplied["children"][0]["id"] = json!("host-id");
    supplied["children"][0]["attrs"] = json!({"id":"authored-id"});
    let tree = api::decode_tree(&supplied.to_string()).unwrap();
    let written = api::Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    assert!(written.output.contains("#authored-id"));
    assert!(!written.output.contains("host-id"));
    assert!(written.diagnostics.is_empty(), "{:?}", written.diagnostics);
}

#[test]
fn drops_retired_identity_with_loss_for_another_version() {
    let mut input = original();
    input["extensions"][0]["version"] = json!("2");
    let result = api::migrate_tree(&input, &MigrateOptions::default()).unwrap();
    let output: Value = serde_json::from_str(&api::encode_tree(&result.tree)).unwrap();
    assert!(output["children"][0].get("id").is_none());
    assert_eq!(result.diagnostics[0].code, "migration-loss");
    assert_eq!(
        result.diagnostics[0].path.as_deref(),
        Some("/children/0/data/carve.identity")
    );
}
