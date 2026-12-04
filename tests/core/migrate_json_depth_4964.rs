//! `migrate-ast` reads a 0.1 tree at the nesting limits, past `serde_json`'s default bound of 128, and refuses
//! a deeper one with a diagnostic (C2-A-171).

use carve::api::{self, MigrateOptions};
use serde_json::Value;

fn nested(levels: usize, open: &str, close: &str, leaf: &str) -> String {
    format!("{}{leaf}{}", open.repeat(levels), close.repeat(levels))
}

fn nested_notes(levels: usize) -> String {
    let tree = nested(
        levels,
        r#"{"type":"admonition","kind":"note","children":["#,
        "]}",
        r#"{"type":"paragraph","children":[{"type":"text","value":"x"}]}"#,
    );
    format!(r#"{{"type":"document","children":[{tree}]}}"#)
}

fn nested_spans(levels: usize) -> String {
    let tree = nested(
        levels,
        r#"{"type":"span","attrs":{"class":"a"},"children":["#,
        "]}",
        r#"{"type":"text","value":"x"}"#,
    );
    format!(r#"{{"type":"document","children":[{{"type":"paragraph","children":[{tree}]}}]}}"#)
}

fn nested_sections(levels: usize) -> String {
    let tree = nested(
        levels,
        r#"{"type":"section","children":["#,
        "]}",
        r#"{"type":"paragraph","children":[{"type":"text","value":"x"}]}"#,
    );
    format!(r#"{{"type":"document","children":[{tree}]}}"#)
}

fn migrate(text: String) -> Result<api::Migrated, api::Error> {
    api::migrate_tree_with(&Value::String(text), &MigrateOptions::default())
}

fn refusal(text: String) -> String {
    let error = migrate(text).expect_err("refused");
    assert_eq!(error.category(), "ast-json-invalid");
    error.to_string()
}

#[test]
fn trees_at_the_nesting_limits_migrate() {
    for text in [nested_notes(199), nested_notes(200), nested_spans(200)] {
        let migrated = migrate(text).unwrap_or_else(|e| panic!("{e}"));
        assert!(api::encode_tree(&migrated.tree).contains(r#""value":"x""#));
    }
}

#[test]
fn sections_do_not_consume_the_block_depth_budget() {
    let result = migrate(nested_sections(617));
    assert!(
        result.is_ok(),
        "sections within the reader bound must migrate: {result:?}"
    );
}

#[test]
fn trees_one_level_past_the_limits_are_refused() {
    for text in [nested_notes(201), nested_spans(201)] {
        assert!(refusal(text).ends_with("tree nesting exceeds 200 levels"));
    }
}

#[test]
fn a_deep_tree_within_the_json_bound_is_refused_before_it_migrates() {
    assert!(refusal(nested_notes(16_000)).ends_with("tree nesting exceeds 200 levels"));
}

#[test]
fn json_past_the_reader_bound_is_refused() {
    let text = nested(40_000, "[", "]", "");
    assert!(refusal(text).ends_with("JSON nesting exceeds the reader bound"));
}
