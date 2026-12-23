use carve::api::{self, MigrateOptions, ParseOptions, WriteOptions};
use serde::Deserialize;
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
    let result =
        api::migrate_tree(&input.to_string(), &MigrateOptions::default()).expect("AST 3 case");
    let output: Value = serde_json::from_str(&api::encode_tree(&result.tree)).expect("AST 3 case");
    assert_eq!(
        output,
        json!({"type":"document","astVersion":"3.0","children":[
            {"type":"paragraph","id":"p-17","children":[{"type":"text","value":"First."}]}
        ]})
    );
    assert!(result.diagnostics.is_empty());
    let repeated =
        api::migrate_tree(&output.to_string(), &MigrateOptions::default()).expect("AST 3 case");
    assert_eq!(
        serde_json::from_str::<Value>(&api::encode_tree(&repeated.tree)).expect("AST 3 case"),
        output
    );
    assert!(repeated.diagnostics.is_empty());
}

#[test]
fn strict_reader_and_distinct_authored_id() {
    assert!(api::decode_tree(&original().to_string(), &api::TreeReadOptions::default()).is_err());
    let parsed = api::parse("First.\n", &ParseOptions::default()).expect("AST 3 case");
    let value: Value = serde_json::from_str(&api::encode_tree(&parsed)).expect("AST 3 case");
    assert_eq!(value["astVersion"], "3.0");
    assert!(value["children"][0].get("id").is_none());
    let mut supplied = value;
    supplied["children"][0]["id"] = json!("host-id");
    supplied["children"][0]["attrs"] = json!({"id":"authored-id"});
    let tree = api::decode_tree(&supplied.to_string(), &api::TreeReadOptions::default())
        .expect("AST 3 case");
    let written = api::Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("AST 3 case");
    assert!(written.source.contains("#authored-id"));
    assert!(!written.source.contains("host-id"));
    assert!(written.diagnostics.is_empty(), "{:?}", written.diagnostics);
}

#[test]
fn drops_retired_identity_with_loss_for_another_version() {
    let mut input = original();
    input["extensions"][0]["version"] = json!("2");
    let result =
        api::migrate_tree(&input.to_string(), &MigrateOptions::default()).expect("AST 3 case");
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
    let result =
        api::migrate_tree(&old.to_string(), &MigrateOptions::default()).expect("AST 3 case");
    let output: Value = serde_json::from_str(&api::encode_tree(&result.tree)).expect("AST 3 case");
    assert_eq!(
        output["metadata"]["fields"]["summary"]["value"][0]["id"],
        "meta"
    );
    assert_eq!(output["children"][0]["id"], "p-17");
    let envelope: Value = serde_json::from_str(result.envelope.as_ref().expect("envelope").json())
        .expect("AST 3 case");
    assert_eq!(envelope["astVersion"], "3.0");
    assert_eq!(envelope["document"], output);
    assert!(envelope.get("extensions").is_none());
}

#[test]
fn migrated_envelopes_keep_reader_normalized_bare_wire() {
    for version in ["2.0", "3.0"] {
        let input = json!({"astVersion":version,
        "extensions":[{"name":"ex.box","version":"1","required":false,"slots":[]}],
        "document":{"type":"document","astVersion":version,"children":[
            {"type":"block_extension","name":"ex.box","version":"1",
                "children":[],"fallback":[{"type":"paragraph","children":[
                    {"type":"text","value":"a\u{0000}b"}]}]}
        ]}});
        let migrated =
            api::migrate_tree(&input.to_string(), &MigrateOptions::default()).expect("migration");
        let wire: Value = serde_json::from_str(&api::encode_tree(&migrated.tree)).expect("wire");
        assert_eq!(wire["extensions"][0]["name"], "ex.box");
        assert_eq!(
            wire["children"][0]["fallback"][0]["children"][0]["value"],
            "a\u{fffd}b"
        );
        let decoded = api::decode_tree(
            &api::encode_tree(&migrated.tree),
            &api::TreeReadOptions::default(),
        )
        .expect("bare tree");
        assert_eq!(api::encode_tree(&decoded), api::encode_tree(&migrated.tree));
    }
}

#[test]
fn migration_preserves_required_extension_declarations() {
    let input = json!({"astVersion":"3.0",
    "extensions":[{"name":"ex.box","version":"1","required":true,"slots":[]}],
    "document":{"type":"document","astVersion":"3.0","children":[
        {"type":"block_extension","name":"ex.box","version":"1",
            "children":[],"fallback":[]}
    ]}});
    let migrated =
        api::migrate_tree(&input.to_string(), &MigrateOptions::default()).expect("migration");
    let wire: Value = serde_json::from_str(&api::encode_tree(&migrated.tree)).expect("wire");
    assert_eq!(wire["extensions"][0]["required"], true);
    let typed =
        carve::ast::owned::wire::to_value(migrated.tree.document()).expect("typed document");
    assert_eq!(typed["extensions"][0]["required"], true);
    let envelope: Value =
        serde_json::from_str(migrated.envelope.as_ref().expect("envelope").json())
            .expect("envelope JSON");
    assert_eq!(envelope["extensions"][0]["required"], true);
}

#[test]
fn migration_loss_escapes_metadata_field_names() {
    let mut input = original();
    input["extensions"][0]["version"] = json!("2");
    input["metadata"] = json!({"fields":{"a/b~c":{"kind":"inlines","value":[
        {"type":"text","value":"x","data":{"carve.identity":{"id":"meta"}}}
    ]}}});
    let migrated =
        api::migrate_tree(&input.to_string(), &MigrateOptions::default()).expect("migration");
    assert!(migrated.diagnostics.iter().any(|entry| {
        entry.path.as_deref() == Some("/metadata/fields/a~1b~0c/value/0/data/carve.identity")
    }));
}

#[test]
fn draft_contract_two_shapes_still_migrate() {
    let mut de = serde_json::Deserializer::from_str(include_str!(concat!(
        env!("OUT_DIR"),
        "/clause_cases.json"
    )));
    de.disable_recursion_limit();
    let corpus = Value::deserialize(&mut de).expect("clause cases");
    for id in ["CC-502", "CC-503", "CC-504"] {
        let case = corpus["cases"]
            .as_array()
            .expect("cases")
            .iter()
            .find(|row| row["id"] == id)
            .expect("draft case");
        let migrated = api::migrate_tree(&case["tree"].to_string(), &MigrateOptions::default())
            .expect("draft migration");
        let tree: Value =
            serde_json::from_str(&api::encode_tree(&migrated.tree)).expect("migrated tree");
        assert_eq!(tree, case["expected"]["tree"], "{id}");
    }
}

fn wrapped(kind: usize, node: &Value) -> Value {
    match kind % 4 {
        0 => json!({"type":"block_quote","children":[node]}),
        1 => json!({"type":"div","children":[node]}),
        2 => json!({"type":"list","marker":{"kind":"bullet","char":"-"},
            "spacing":"tight","children":[{"type":"list_item","children":[node]}]}),
        _ => json!({"type":"admonition","kind":"note","children":[node]}),
    }
}

#[test]
fn core_identity_migration_covers_1024_container_and_sibling_variants() {
    let sibling = json!({"type":"paragraph","children":[{"type":"text","value":"s"}]});
    let mut verified = 0;
    for shape in 0..4 {
        for depth in 0..4 {
            for prefix in 0..8 {
                for suffix in 0..8 {
                    let mut before = json!({"type":"paragraph",
                        "data":{"carve.identity":{"id":"host"}},
                        "children":[{"type":"text","value":"target"}]});
                    let mut after = json!({"type":"paragraph","id":"host",
                        "children":[{"type":"text","value":"target"}]});
                    for level in 0..depth {
                        before = wrapped(shape + level, &before);
                        after = wrapped(shape + level, &after);
                    }
                    let mut old_children = vec![sibling.clone(); prefix];
                    old_children.push(before);
                    old_children.extend(vec![sibling.clone(); suffix]);
                    let mut expected_children = vec![sibling.clone(); prefix];
                    expected_children.push(after);
                    expected_children.extend(vec![sibling.clone(); suffix]);
                    let old = json!({"type":"document","astVersion":"2.0",
                        "extensions":[{"name":"carve.identity","version":"1","required":false,"slots":[]}],
                        "children":old_children});
                    let expected = json!({"type":"document","astVersion":"3.0",
                        "children":expected_children});
                    let result = api::migrate_tree(&old.to_string(), &MigrateOptions::default())
                        .expect("variant migration");
                    let output: Value = serde_json::from_str(&api::encode_tree(&result.tree))
                        .expect("variant output");
                    assert_eq!(
                        output, expected,
                        "shape {shape}, depth {depth}, prefix {prefix}, suffix {suffix}"
                    );
                    verified += 1;
                }
            }
        }
    }
    assert_eq!(verified, 1024);
}
