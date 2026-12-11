use carve::api::incremental::{TextChange, parse_snapshot_with_prior_tree, reparse};
use carve::api::{self, Carve, ParseOptions, RenderOptions, WriteOptions};
use serde_json::{Value, json};

fn declared(children: &Value) -> Value {
    json!({
        "type": "document", "astVersion": "3.0",
        "children": children
    })
}

fn paragraph(id: &str, text: &str) -> Value {
    json!({"type":"paragraph", "id":id,
        "children":[{"type":"text","value":text}]})
}

#[test]
fn declared_host_ids_are_validated_in_structural_order() {
    let accepted = declared(&json!([paragraph("p-17", "First.")]));
    api::decode_tree(&accepted.to_string(), &api::TreeReadOptions::default()).unwrap();
    let duplicate = declared(&json!([
        paragraph("p-17", "First."),
        paragraph("p-17", "Second.")
    ]));
    assert!(
        api::decode_tree(&duplicate.to_string(), &api::TreeReadOptions::default())
            .unwrap_err()
            .to_string()
            .contains("/children/1/id")
    );
    let mut empty = accepted.clone();
    empty["children"][0]["id"] = json!("");
    assert!(
        api::decode_tree(&empty.to_string(), &api::TreeReadOptions::default())
            .unwrap_err()
            .to_string()
            .contains("/children/0/id")
    );
    let mut retired = accepted;
    retired["extensions"] =
        json!([{"name":"carve.identity","version":"1","required":false,"slots":[]}]);
    assert!(
        api::decode_tree(&retired.to_string(), &api::TreeReadOptions::default())
            .unwrap_err()
            .to_string()
            .contains("/extensions")
    );
}

#[test]
fn duplicate_id_in_metadata_inline_value_is_refused() {
    let mut tree = declared(&json!([paragraph("dup", "Body.")]));
    tree["metadata"] = json!({"fields":{"extra":{"kind":"inlines","value":[
        {"type":"text","value":"Meta","id":"dup"}
    ]}}});
    let error = api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("/metadata/fields/extra/value/0/id"),
        "{error}"
    );
}

#[test]
fn duplicate_id_path_escapes_metadata_field_names() {
    let mut tree = declared(&json!([paragraph("dup", "Body.")]));
    tree["metadata"] = json!({"fields":{"a/b~c":{"kind":"inlines","value":[
        {"type":"text","value":"Meta","id":"dup"}
    ]}}});
    let error = api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("/metadata/fields/a~1b~0c/value/0/id"),
        "{error}"
    );
}

#[test]
fn retired_identity_declaration_is_refused_at_any_version() {
    let mut value = declared(&json!([paragraph("p-17", "First.")]));
    value["extensions"] =
        json!([{"name":"carve.identity","version":"2","required":false,"slots":[]}]);
    assert!(
        api::decode_tree(&value.to_string(), &api::TreeReadOptions::default())
            .unwrap_err()
            .to_string()
            .contains("/extensions")
    );
}

#[test]
fn edited_text_does_not_keep_its_host_id() {
    let source = "First.";
    let parsed = api::parse(source, &ParseOptions::default()).unwrap();
    let mut prior: Value = serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
    prior["children"][0]["children"][0]["id"] = json!("text");
    let prior = api::decode_tree(&prior.to_string(), &api::TreeReadOptions::default()).unwrap();
    let first = parse_snapshot_with_prior_tree(source, &prior).unwrap();
    let kept = carve::ast::owned::wire::to_value(first.tree()).unwrap();
    assert_eq!(
        kept.pointer("/children/0/children/0/id"),
        Some(&json!("text"))
    );
    let second = reparse(&first.snapshot, &[TextChange::new(1..2, "x")]).unwrap();
    let tree = carve::ast::owned::wire::to_value(second.tree()).unwrap();
    assert!(tree.pointer("/children/0/children/0/id").is_none());
}

#[test]
fn patch_keeps_moved_ids_and_refuses_copied_ids() {
    let tree = api::decode_tree(
        &declared(&json!([
            paragraph("one", "First."),
            paragraph("two", "Second.")
        ]))
        .to_string(),
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    let moved = api::apply_patch(
        &tree,
        &api::JsonPatch::from_value(serde_json::Value::Array(vec![
            json!({"op":"move","from":"/children/1","path":"/children/0"}),
        ]))
        .unwrap(),
        &api::PatchOptions::default(),
    )
    .unwrap();
    let result: Value = serde_json::from_str(&api::encode_tree(&moved)).unwrap();
    assert_eq!(result["children"][0]["id"], "two");
    assert!(
        api::apply_patch(
            &tree,
            &api::JsonPatch::from_value(serde_json::Value::Array(vec![
                json!({"op":"copy","from":"/children/0","path":"/children/2"})
            ]))
            .unwrap(),
            &api::PatchOptions::default()
        )
        .is_err()
    );
}

#[test]
fn host_id_has_no_html_or_writer_output_or_loss() {
    let tree = api::decode_tree(
        &declared(&json!([paragraph("p-17", "First.")])).to_string(),
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    let plain = api::parse("First.", &ParseOptions::default()).unwrap();
    let carve = Carve::new();
    let tagged = carve
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    let ordinary = carve
        .write_with_diagnostics(&plain, &WriteOptions::default())
        .unwrap();
    assert_eq!(tagged.source, ordinary.source);
    assert!(tagged.diagnostics.is_empty(), "{:?}", tagged.diagnostics);
    assert_eq!(
        api::render_tree(&tree, &RenderOptions::default()).unwrap(),
        api::render_tree(&plain, &RenderOptions::default()).unwrap()
    );
}

#[test]
fn editor_carries_host_id_past_sibling_insertion() {
    let source = "First.\n\nSecond.";
    let parsed = api::parse(source, &ParseOptions::default()).unwrap();
    let mut prior: Value = serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
    prior["children"][1]["id"] = json!("second");
    let prior = api::decode_tree(&prior.to_string(), &api::TreeReadOptions::default()).unwrap();
    let first = parse_snapshot_with_prior_tree(source, &prior).unwrap();
    let second = reparse(&first.snapshot, &[TextChange::new(8..8, "New.\n\n")]).unwrap();
    let value = carve::ast::owned::wire::to_value(second.tree()).unwrap();
    assert_eq!(value["children"][2]["id"], "second");
    assert!(value["children"][1].get("id").is_none());
}

#[test]
fn deleting_a_paragraph_keeps_the_survivors_host_id() {
    let source = "First.\n\nSecond.";
    let parsed = api::parse(source, &ParseOptions::default()).unwrap();
    let mut prior: Value = serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
    prior["children"][0]["id"] = json!("first");
    prior["children"][1]["id"] = json!("second");
    let prior = api::decode_tree(&prior.to_string(), &api::TreeReadOptions::default()).unwrap();
    let first = parse_snapshot_with_prior_tree(source, &prior).unwrap();
    let second = reparse(&first.snapshot, &[TextChange::new(0..8, "")]).unwrap();
    let value = carve::ast::owned::wire::to_value(second.tree()).unwrap();
    assert_eq!(value["children"][0]["id"], "second");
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
    let parsed = api::parse(source, &ParseOptions::default()).unwrap();
    let mut prior: Value = serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
    prior.pointer_mut(path).unwrap()["id"] = json!(id);
    let prior = api::decode_tree(&prior.to_string(), &api::TreeReadOptions::default()).unwrap();
    let first = parse_snapshot_with_prior_tree(source, &prior).unwrap();
    let second = reparse(&first.snapshot, &[TextChange::new(at..remove_to, insert)]).unwrap();
    let value = carve::ast::owned::wire::to_value(second.tree()).unwrap();
    assert_eq!(value.pointer(&format!("{new_path}/id")), Some(&json!(id)));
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
fn editor_keeps_positionless_column_host_id() {
    let source = "|= A |= B |\n| x | y |\n\nAfter.";
    let value = edited_identity(
        source,
        "/children/0/columns/0",
        "a",
        source.len(),
        source.len(),
        " More.",
        "/children/0/columns/0",
    );
    assert!(value.pointer("/children/0/columns/1/id").is_none());
}
