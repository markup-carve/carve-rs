//! carve-rs#6536: the record checks of the corpus runners fail on a record that differs.

use crate::record::{Record, Sources, assert_known_fields, check_record};
use serde_json::{Value, json};

/// The checks that fail for `expected` on two entries of an input and of a file `b`.
fn failed(expected: &Value) -> Vec<String> {
    failed_with(expected, Some(1))
}

fn failed_with(expected: &Value, suppressed: Option<u64>) -> Vec<String> {
    let files = json!({"b": {"text": "é\nxy\n"}});
    let sources = Sources {
        input: "é\nab\n",
        files: Some(&files),
    };
    let record = Record {
        entries: vec![
            json!({"code": "one", "channel": "parse", "severity": "warning", "path": "/children/0",
                "foreignType": "p", "range": {"startOffset": 3, "endOffset": 4}}),
            json!({"code": "two", "channel": "parse", "severity": "hint", "file": "b",
                "range": {"startOffset": 4, "endOffset": 5},
                "includedBy": [{"range": {"startOffset": 3, "endOffset": 5}}]}),
        ],
        suppressed,
    };
    let mut out = Vec::new();
    check_record(expected, &record, &sources, &mut |field, ok, _| {
        if !ok {
            out.push(field.to_string());
        }
    });
    out
}

#[test]
fn a_record_that_agrees_passes() {
    for expected in [
        json!({"diagnostics": ["two"], "notReported": ["three"], "suppressed": 1}),
        json!({"diagnostics": ["two", "one"], "diagnosticsComplete": true}),
        json!({"diagnostics": ["one", "two"], "diagnosticsComplete": true, "diagnosticsOrdered": true}),
        json!({"diagnostics": [
            {"code": "one", "path": "/children/0", "foreignType": "p", "line": 2, "column": 1,
                "endLine": 2, "endColumn": 2, "range": {"startOffset": 3, "endOffset": 4}},
            {"code": "two", "file": "b", "line": 2, "column": 2,
                "includedBy": [{"line": 2, "column": 1}]}]}),
    ] {
        assert_eq!(failed(&expected), [""; 0], "{expected}");
    }
}

#[test]
fn each_stated_field_is_compared() {
    for (field, value) in [
        ("channel", json!("lint")),
        ("severity", json!("hint")),
        ("path", json!("/children/1")),
        ("foreignType", json!("div")),
        ("file", json!("b")),
        ("line", json!(1)),
        ("column", json!(2)),
        ("endLine", json!(1)),
        ("endColumn", json!(3)),
        ("range", json!({"startOffset": 3, "endOffset": 5})),
        ("includedBy", json!([{"line": 2, "column": 1}])),
    ] {
        let mut want = json!({"code": "one"});
        want[field] = value;
        let expected = json!({"diagnostics": [want]});
        assert_eq!(
            failed(&expected),
            ["diagnostic:one", "diagnostics"],
            "{field}"
        );
    }
}

#[test]
fn the_order_the_count_and_the_suppressed_entries_are_compared() {
    for (expected, field) in [
        (
            json!({"diagnostics": ["two", "one"], "diagnosticsComplete": true, "diagnosticsOrdered": true}),
            "diagnosticsComplete",
        ),
        (
            json!({"diagnostics": ["one"], "diagnosticsComplete": true}),
            "diagnosticsComplete",
        ),
        (json!({"diagnostics": ["one", "one"]}), "diagnostics"),
        (json!({"notReported": ["two"]}), "notReported:two"),
        (json!({"suppressed": 0}), "suppressed"),
    ] {
        assert_eq!(failed(&expected), [field], "{expected}");
    }
}

#[test]
fn a_reply_without_a_suppressed_count_is_no_zero() {
    let expected = json!({"suppressed": 0});
    assert_eq!(failed_with(&expected, None), ["suppressed"]);
    assert_eq!(failed_with(&expected, Some(0)), [""; 0]);
}

#[test]
#[should_panic(expected = "does not compare the field messageWhen")]
fn an_unknown_entry_field_panics() {
    failed(&json!({"diagnostics": [{"code": "one", "messageWhen": "x"}]}));
}

#[test]
#[should_panic(expected = "does not compare expected.other")]
fn an_unknown_expectation_panics() {
    assert_known_fields("X", &json!({"other": 1}), &["html"]);
}
