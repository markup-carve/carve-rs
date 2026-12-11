//! The 0.2.1 shapes of the tree calls: one trailing options argument, results
//! that can grow, and source patches over text or bytes (carve-rs#5631).

use carve::api::{
    self, ByteRange, FormatOptions, LintOptions, MigrateOptions, ParseOptions, SourcePatchResult,
    SourceSnapshot, TableAssessment, TreeReadOptions, extension::ExtensionDeclaration,
};
use carve::api::{Cause, Includes, Request};
use serde_json::json;
use std::sync::Arc;

fn widget() -> [ExtensionDeclaration; 1] {
    let mut declaration = ExtensionDeclaration::new("example.widget", "1");
    declaration.required = true;
    declaration.slots = vec!["body".into()];
    [declaration]
}

fn widget_tree(text: &str, read: &TreeReadOptions<'_>) -> api::Tree {
    let json = json!({
        "type": "document", "astVersion": "3.0",
        "extensions": [{"name": "example.widget", "version": "1", "required": true, "slots": ["body"]}],
        "children": [{"type": "paragraph", "children": [{"type": "text", "value": text}]}]
    });
    api::decode_tree(&json.to_string(), read).expect("registered tree")
}

#[test]
fn lint_returns_its_record_and_the_held_back_count() {
    let source = "{{ a.crv }}\n".repeat(101);
    let mut options = LintOptions::default();
    options.includes = Some(Includes::new(Arc::new(|_: &Request<'_>| {
        Err(Cause::NotFound)
    })));
    let linted = api::lint(source.as_str(), &options).expect("lint");
    let kept = linted
        .diagnostics
        .iter()
        .filter(|e| e.code == "include-not-found")
        .count();
    assert_eq!((kept, linted.suppressed_diagnostics), (100, 1));
}

#[test]
fn summarize_tree_changes_reads_both_trees_with_the_given_declarations() {
    let registered = widget();
    let mut read = TreeReadOptions::default();
    read.extensions = &registered;
    let before = widget_tree("a", &read);
    let after = widget_tree("b", &read);
    let changes = api::summarize_tree_changes(&before, &after, &read).expect("summary");
    assert_eq!(changes.len(), 1);
    assert_eq!(
        api::summarize_tree_changes(&before, &after, &TreeReadOptions::default())
            .expect("a built tree is taken as read"),
        changes
    );
    let wrong = [ExtensionDeclaration::new("example.widget", "2")];
    let mut other = TreeReadOptions::default();
    other.extensions = &wrong;
    assert!(matches!(
        api::summarize_tree_changes(&before, &after, &other),
        Err(api::Error::Tree(_))
    ));
}

#[test]
fn create_source_patch_checks_both_trees_with_the_given_declarations() {
    let registered = widget();
    let mut read = TreeReadOptions::default();
    read.extensions = &registered;
    let snapshot = SourceSnapshot::parse("a\n", &ParseOptions::default()).expect("snapshot");
    let target = widget_tree("b", &read);
    assert!(matches!(
        api::create_source_patch(&snapshot, &target, &TreeReadOptions::default()),
        Err(api::Error::Tree(_))
    ));
    assert!(api::create_source_patch(&snapshot, &target, &read).is_ok());
}

#[test]
fn apply_source_patch_returns_the_medium_it_was_given() {
    let source = "a\n";
    let target = api::parse("b\n", &ParseOptions::default()).expect("target");
    let snapshot = SourceSnapshot::parse(source, &ParseOptions::default()).expect("snapshot");
    let SourcePatchResult::Ready { patch, .. } =
        api::create_source_patch(&snapshot, &target, &TreeReadOptions::default()).expect("plan")
    else {
        panic!("a paragraph edit has a patch");
    };
    let text: String = api::apply_source_patch(source, &patch).expect("text");
    let owned: String = api::apply_source_patch(&source.to_owned(), &patch).expect("text");
    let bytes: Vec<u8> = api::apply_source_patch(source.as_bytes(), &patch).expect("bytes");
    let array: Vec<u8> = api::apply_source_patch(b"a\n", &patch).expect("bytes");
    let vec: Vec<u8> = api::apply_source_patch(&source.as_bytes().to_vec(), &patch).expect("bytes");
    assert_eq!(text, "b\n");
    assert_eq!(owned, text);
    assert_eq!(bytes, text.as_bytes());
    assert_eq!(array, bytes);
    assert_eq!(vec, bytes);
}

#[test]
fn format_source_patch_takes_text_or_bytes() {
    let source = "#  Title\n";
    let options = FormatOptions::default();
    let from_text = api::format_source_patch(source, &options).expect("text");
    let from_bytes = api::format_source_patch(source.as_bytes(), &options).expect("bytes");
    let from_array = api::format_source_patch(b"#  Title\n", &options).expect("byte array");
    assert_eq!(from_text, from_bytes);
    assert_eq!(from_array, from_bytes);
    let SourcePatchResult::Ready { patch, .. } = from_text else {
        panic!("formatting a heading has a patch");
    };
    assert_eq!(
        api::apply_source_patch(source, &patch).expect("apply"),
        api::Carve::default()
            .format(source, &options)
            .expect("format")
    );
}

#[test]
fn migrate_tree_reads_json_text_and_returns_a_typed_envelope() {
    let old = json!({"astVersion": "1.2", "vocabulary": {"x": 1}, "document": {
        "type": "document", "astVersion": "1.2",
        "children": [{"type": "paragraph", "children": [{"type": "text", "value": "a"}]}]
    }});
    let migrated =
        api::migrate_tree(&old.to_string(), &MigrateOptions::default()).expect("migrate");
    let envelope: serde_json::Value =
        serde_json::from_str(migrated.envelope.as_ref().expect("envelope").json())
            .expect("envelope JSON");
    assert_eq!(envelope["astVersion"], "3.0");
    assert_eq!(envelope["vocabulary"], json!({"x": 1}));
    let bare = api::migrate_tree(&old["document"].to_string(), &MigrateOptions::default())
        .expect("migrate bare tree");
    assert!(bare.envelope.is_none());
    assert!(api::migrate_tree("not json", &MigrateOptions::default()).is_err());
}

#[test]
fn source_range_and_table_assessment_keep_their_wire_names() {
    assert_eq!(
        serde_json::to_value(ByteRange::new(1, 3)).expect("range"),
        json!({"startOffset": 1, "endOffset": 3})
    );
    assert_eq!(
        serde_json::to_value(TableAssessment::TableStructureV2).expect("assessment"),
        json!("table-structure-v2")
    );
    assert_eq!(
        TableAssessment::TableStructureV2.name(),
        "table-structure-v2"
    );
}
