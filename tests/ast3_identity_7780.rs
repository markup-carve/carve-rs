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
    let result = api::migrate_tree(&input, &MigrateOptions::default()).expect("AST 3 case");
    let output: Value = serde_json::from_str(&api::encode_tree(&result.tree)).expect("AST 3 case");
    assert_eq!(
        output,
        json!({"type":"document","astVersion":"3.0","children":[
            {"type":"paragraph","id":"p-17","children":[{"type":"text","value":"First."}]}
        ]})
    );
    assert!(result.diagnostics.is_empty());
    let repeated = api::migrate_tree(&output, &MigrateOptions::default()).expect("AST 3 case");
    assert_eq!(
        serde_json::from_str::<Value>(&api::encode_tree(&repeated.tree)).expect("AST 3 case"),
        output
    );
    assert!(repeated.diagnostics.is_empty());
}

#[test]
fn strict_reader_and_distinct_authored_id() {
    assert!(api::decode_tree(&original().to_string()).is_err());
    let parsed = api::parse("First.\n", &Options::default()).expect("AST 3 case");
    let value: Value = serde_json::from_str(&api::encode_tree(&parsed)).expect("AST 3 case");
    assert_eq!(value["astVersion"], "3.0");
    assert!(value["children"][0].get("id").is_none());
    let mut supplied = value;
    supplied["children"][0]["id"] = json!("host-id");
    supplied["children"][0]["attrs"] = json!({"id":"authored-id"});
    let tree = api::decode_tree(&supplied.to_string()).expect("AST 3 case");
    let written = api::Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("AST 3 case");
    assert!(written.output.contains("#authored-id"));
    assert!(!written.output.contains("host-id"));
    assert!(written.diagnostics.is_empty(), "{:?}", written.diagnostics);
}

#[test]
fn drops_retired_identity_with_loss_for_another_version() {
    let mut input = original();
    input["extensions"][0]["version"] = json!("2");
    let result = api::migrate_tree(&input, &MigrateOptions::default()).expect("AST 3 case");
    let output: Value = serde_json::from_str(&api::encode_tree(&result.tree)).expect("AST 3 case");
    assert!(output["children"][0].get("id").is_none());
    assert_eq!(result.diagnostics[0].code, "migration-loss");
    assert_eq!(
        result.diagnostics[0].path.as_deref(),
        Some("/children/0/data/carve.identity")
    );
}

#[test]
fn migrates_an_envelope_declaration_and_metadata_node() {
    let mut document = original();
    let declaration = document["extensions"].take();
    document
        .as_object_mut()
        .expect("document")
        .remove("extensions");
    document["metadata"] = json!({"fields":{"summary":{"kind":"inlines","value":[
        {"type":"text","value":"Meta","data":{"carve.identity":{"id":"meta"}}}
    ]}}});
    let old = json!({"astVersion":"2.0","extensions":declaration,"document":document});
    let result = api::migrate_tree(&old, &MigrateOptions::default()).expect("AST 3 case");
    let output: Value = serde_json::from_str(&api::encode_tree(&result.tree)).expect("AST 3 case");
    assert_eq!(
        output["metadata"]["fields"]["summary"]["value"][0]["id"],
        "meta"
    );
    assert_eq!(output["children"][0]["id"], "p-17");
    let envelope: Value =
        serde_json::from_str(result.envelope.as_deref().expect("envelope")).expect("AST 3 case");
    assert_eq!(envelope["astVersion"], "3.0");
    assert_eq!(envelope["document"], output);
    assert!(envelope.get("extensions").is_none());
}

#[test]
fn draft_contract_two_shapes_still_migrate() {
    let corpus: Value = serde_json::from_str(include_str!("../spec-conformance/clause-cases.json"))
        .expect("clause cases");
    for id in ["CC-502", "CC-503", "CC-504"] {
        let case = corpus["cases"]
            .as_array()
            .expect("cases")
            .iter()
            .find(|row| row["id"] == id)
            .expect("draft case");
        let migrated =
            api::migrate_tree(&case["tree"], &MigrateOptions::default()).expect("draft migration");
        let tree: Value =
            serde_json::from_str(&api::encode_tree(&migrated.tree)).expect("migrated tree");
        assert_eq!(tree, case["expected"]["tree"], "{id}");
    }
}
