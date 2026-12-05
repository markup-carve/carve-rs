use carve::api::{self, Carve, Options, WriteOptions};
use carve::{TextChange, parse_snapshot_with_prior_tree, reparse};
use serde_json::{Value, json};

fn declared(children: &Value) -> Value {
    json!({
        "type": "document", "astVersion": "2.0",
        "extensions": [{"name": "carve.identity", "version": "1", "required": false, "slots": []}],
        "children": children
    })
}

fn paragraph(id: &str, text: &str) -> Value {
    json!({"type":"paragraph", "data":{"carve.identity":{"id":id}},
        "children":[{"type":"text","value":text}]})
}

#[test]
fn declared_host_ids_are_validated_in_structural_order() {
    let accepted = declared(&json!([paragraph("p-17", "First.")]));
    api::decode_tree(&accepted.to_string()).unwrap();
    let duplicate = declared(&json!([
        paragraph("p-17", "First."),
        paragraph("p-17", "Second.")
    ]));
    assert!(
        api::decode_tree(&duplicate.to_string())
            .unwrap_err()
            .to_string()
            .contains("/children/1/data/carve.identity/id")
    );
    let mut empty = accepted.clone();
    empty["children"][0]["data"]["carve.identity"]["id"] = json!("");
    assert!(
        api::decode_tree(&empty.to_string())
            .unwrap_err()
            .to_string()
            .contains("/children/0/data/carve.identity/id")
    );
    let mut wrong_slots = accepted;
    wrong_slots["extensions"][0]["slots"] = json!(["extra"]);
    assert!(
        api::decode_tree(&wrong_slots.to_string())
            .unwrap_err()
            .to_string()
            .contains("/extensions")
    );
}

#[test]
fn duplicate_id_in_metadata_inline_value_is_refused() {
    let mut tree = declared(&json!([paragraph("dup", "Body.")]));
    tree["metadata"] = json!({"fields":{"extra":{"kind":"inlines","value":[
        {"type":"text","value":"Meta","data":{"carve.identity":{"id":"dup"}}}
    ]}}});
    let error = api::decode_tree(&tree.to_string()).unwrap_err().to_string();
    assert!(
        error.contains("/metadata/fields/extra/value/0/data/carve.identity/id"),
        "{error}"
    );
}

#[test]
fn duplicate_id_path_escapes_metadata_field_names() {
    let mut tree = declared(&json!([paragraph("dup", "Body.")]));
    tree["metadata"] = json!({"fields":{"a/b~c":{"kind":"inlines","value":[
        {"type":"text","value":"Meta","data":{"carve.identity":{"id":"dup"}}}
    ]}}});
    let error = api::decode_tree(&tree.to_string()).unwrap_err().to_string();
    assert!(
        error.contains("/metadata/fields/a~1b~0c/value/0/data/carve.identity/id"),
        "{error}"
    );
}

#[test]
fn unknown_optional_version_stays_opaque() {
    let mut value = declared(&json!([paragraph("p-17", "First.")]));
    value["extensions"][0]["version"] = json!("2");
    value["children"][0]["data"]["carve.identity"] = json!({"opaque":12});
    let tree = api::decode_tree(&value.to_string()).unwrap();
    let written = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    assert!(
        written
            .diagnostics
            .iter()
            .any(|entry| entry.code == "field-unspellable")
    );
}

#[test]
fn edited_text_does_not_keep_its_session_id_from_a_host_id() {
    let source = "First.";
    let parsed = api::parse(source, &Options::default()).unwrap();
    let mut prior: Value = serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
    prior["extensions"] = declared(&json!([]))["extensions"].clone();
    prior["children"][0]["children"][0]["data"] = json!({"carve.identity":{"id":"text"}});
    let prior = api::decode_tree(&prior.to_string()).unwrap();
    let first = parse_snapshot_with_prior_tree(source, &prior).unwrap();
    let old_id = first
        .node_identity
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .find(|entry| entry.path == "/children/0/children/0")
        .unwrap()
        .id
        .clone();
    let second = reparse(first.snapshot, &[TextChange::new(1..2, "x")]).unwrap();
    let tree = serde_json::to_value(&second.document).unwrap();
    assert!(
        tree.pointer("/children/0/children/0/data/carve.identity")
            .is_none()
    );
    let new_id = &second
        .node_identity
        .unwrap()
        .nodes
        .into_iter()
        .find(|entry| entry.path == "/children/0/children/0")
        .unwrap()
        .id;
    assert_ne!(new_id, &old_id);
}

#[test]
fn patch_keeps_moved_ids_and_refuses_copied_ids() {
    let tree = api::decode_tree(
        &declared(&json!([
            paragraph("one", "First."),
            paragraph("two", "Second.")
        ]))
        .to_string(),
    )
    .unwrap();
    let moved = api::apply_patch(
        &tree,
        &[json!({"op":"move","from":"/children/1","path":"/children/0"})],
        None,
    )
    .unwrap();
    let result: Value = serde_json::from_str(&api::encode_tree(&moved)).unwrap();
    assert_eq!(result["children"][0]["data"]["carve.identity"]["id"], "two");
    assert!(
        api::apply_patch(
            &tree,
            &[json!({"op":"copy","from":"/children/0","path":"/children/2"})],
            None
        )
        .is_err()
    );
}

#[test]
fn host_id_has_no_html_or_writer_output_or_loss() {
    let tree =
        api::decode_tree(&declared(&json!([paragraph("p-17", "First.")])).to_string()).unwrap();
    let plain = api::parse("First.", &Options::default()).unwrap();
    let carve = Carve::new();
    let tagged = carve
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    let ordinary = carve
        .write_with_diagnostics(&plain, &WriteOptions::default())
        .unwrap();
    assert_eq!(tagged.output, ordinary.output);
    assert!(tagged.diagnostics.is_empty());
    assert_eq!(
        api::render_tree(&tree, &Options::default()).unwrap(),
        api::render_tree(&plain, &Options::default()).unwrap()
    );
}

#[test]
fn editor_carries_host_id_past_sibling_insertion() {
    let source = "First.\n\nSecond.";
    let parsed = api::parse(source, &Options::default()).unwrap();
    let mut prior: Value = serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
    prior["extensions"] = declared(&json!([]))["extensions"].clone();
    prior["children"][1]["data"] = json!({"carve.identity":{"id":"second"}});
    let prior = api::decode_tree(&prior.to_string()).unwrap();
    let first = parse_snapshot_with_prior_tree(source, &prior).unwrap();
    let second = reparse(first.snapshot, &[TextChange::new(8..8, "New.\n\n")]).unwrap();
    let value = serde_json::to_value(second.document).unwrap();
    assert_eq!(
        value["children"][2]["data"]["carve.identity"]["id"],
        "second"
    );
    assert!(value["children"][1].get("data").is_none());
}

#[test]
fn deleting_a_paragraph_keeps_the_survivors_host_id() {
    let source = "First.\n\nSecond.";
    let parsed = api::parse(source, &Options::default()).unwrap();
    let mut prior: Value = serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
    prior["extensions"] = declared(&json!([]))["extensions"].clone();
    prior["children"][0]["data"] = json!({"carve.identity":{"id":"first"}});
    prior["children"][1]["data"] = json!({"carve.identity":{"id":"second"}});
    let prior = api::decode_tree(&prior.to_string()).unwrap();
    let first = parse_snapshot_with_prior_tree(source, &prior).unwrap();
    let second = reparse(first.snapshot, &[TextChange::new(0..8, "")]).unwrap();
    let value = serde_json::to_value(second.document).unwrap();
    assert_eq!(
        value["children"][0]["data"]["carve.identity"]["id"],
        "second"
    );
}

fn edited_identity(
    source: &str,
    path: &str,
    id: &str,
    at: usize,
    remove_to: usize,
    insert: &str,
    new_path: &str,
) -> Value {
    let parsed = api::parse(source, &Options::default()).unwrap();
    let mut prior: Value = serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
    prior["extensions"] = declared(&json!([]))["extensions"].clone();
    prior.pointer_mut(path).unwrap()["data"] = json!({"carve.identity":{"id":id}});
    let prior = api::decode_tree(&prior.to_string()).unwrap();
    let first = parse_snapshot_with_prior_tree(source, &prior).unwrap();
    let second = reparse(first.snapshot, &[TextChange::new(at..remove_to, insert)]).unwrap();
    let value = serde_json::to_value(second.document).unwrap();
    assert_eq!(
        value.pointer(&format!("{new_path}/data/carve.identity/id")),
        Some(&json!(id))
    );
    value
}

#[test]
fn editor_carries_nested_id_through_container_changes() {
    let source = "> First.\n>\n> Second.";
    let second = source.find("> Second.").unwrap();
    edited_identity(
        source,
        "/children/0/children/1",
        "second",
        second,
        second,
        "> New.\n>\n",
        "/children/0/children/2",
    );
    edited_identity(
        source,
        "/children/0/children/1",
        "second",
        0,
        0,
        "> New.\n>\n",
        "/children/0/children/2",
    );
    edited_identity(
        source,
        "/children/0/children/1",
        "second",
        0,
        second,
        "",
        "/children/0/children/0",
    );
}

#[test]
fn editor_carries_positionless_table_columns() {
    let source = "| A | B |\n|---|---|\n| x | y |\n\nAfter.";
    edited_identity(
        source,
        "/children/0/columns/0",
        "first-column",
        source.len(),
        source.len(),
        " More.",
        "/children/0/columns/0",
    );
    let source = "| A | B |\n|---|---|\n| x | y |";
    let at = source.find(" | B").unwrap();
    edited_identity(
        source,
        "/children/0/columns/1",
        "b",
        at,
        at,
        " | C",
        "/children/0/columns/2",
    );
}

#[test]
fn editor_matches_duplicate_column_labels_through_cells() {
    let source = "|= A |= A |\n| x | y |";
    let at = source[1..].find("|= A").unwrap() + 1;
    edited_identity(
        source,
        "/children/0/columns/0",
        "first",
        at,
        at,
        "|= C ",
        "/children/0/columns/0",
    );
    edited_identity(
        source,
        "/children/0/columns/1",
        "second",
        at,
        at,
        "|= C ",
        "/children/0/columns/2",
    );
}

#[test]
fn editor_keeps_positionless_column_session_id() {
    let source = "|= A |= B |\n| x | y |\n\nAfter.";
    let parsed = api::parse(source, &Options::default()).unwrap();
    let mut prior: Value = serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
    prior["extensions"] = declared(&json!([]))["extensions"].clone();
    prior["children"][0]["columns"][0]["data"] = json!({"carve.identity":{"id":"a"}});
    let prior = api::decode_tree(&prior.to_string()).unwrap();
    let first = parse_snapshot_with_prior_tree(source, &prior).unwrap();
    let before = first
        .node_identity
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .find(|entry| entry.path == "/children/0/columns/0")
        .unwrap()
        .id
        .clone();
    let second = reparse(
        first.snapshot,
        &[TextChange::new(source.len()..source.len(), " More.")],
    )
    .unwrap();
    let after = second
        .node_identity
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .find(|entry| entry.path == "/children/0/columns/0")
        .unwrap()
        .id
        .clone();
    assert_eq!(before, after);
}
