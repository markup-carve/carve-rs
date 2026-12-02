//! carve#7238: each dropped footnote-definition attribute block is reported
//! once at its own source line, wherever the definition sits (carve-js#6043).

use carve::api::json::call;
use serde_json::{Value, json};

fn djot(source: &str) -> Value {
    let response: Value = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": "djot", "source": source}).to_string(),
    ))
    .unwrap();
    response["ok"].clone()
}

fn dropped_lines(source: &str) -> Vec<(String, u64)> {
    djot(source)["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["code"].as_str().unwrap().to_string(),
                d["sourceLine"].as_u64().unwrap_or(0),
            )
        })
        .collect()
}

#[test]
fn reports_the_attribute_block_line_in_containers() {
    for (input, line) in [
        ("- {.c}\n  [^n]: note\n\nx[^n]", 1),
        ("- {.c}\n  [^n]: note\n\n  a\n\n  b\n\nx[^n]", 1),
        ("- {.c}\n  [^n]: note\n\n  a\n- b\n\nx[^n]", 1),
        ("-\t{.c}\n\t[^n]: note\n\n\tpara2\n\nx[^n]", 1),
        ("- {.c}\n  [^n]: note\n- b\n\nx[^n]", 1),
        ("1. {.c}\n   [^n]: note\n\nx[^n]", 1),
        ("a. {.c}\n   [^n]: note\n\nx[^n]", 1),
        ("iv. {.c}\n    [^n]: note\n\nx[^n]", 1),
        ("> - {.c}\n>   [^n]: note\n>\n> x[^n]", 1),
        ("- {.c}\n[^n]: note\n\nx[^n]", 1),
        ("- a\n- {.c}\n  [^n]: note\n\nx[^n]", 2),
        ("{.a}\n- {.b}\n  [^n]: note\n\nx[^n]", 2),
        ("{.a}\n> {.b}\n> [^n]: note\n>\n> x[^n]", 2),
        ("{.c}\n\n[^n]: note\n\nx[^n]", 1),
    ] {
        assert_eq!(
            dropped_lines(input),
            vec![("import-attribute-dropped".to_string(), line)],
            "{input:?}"
        );
    }
}

#[test]
fn keeps_a_quote_attribute_and_reports_each_note_block_once() {
    let input = "{.a}\n> {.b}\n> {.c}\n> [^n]: note\n>\n> x[^n]";
    assert!(djot(input)["source"].as_str().unwrap().contains("{.a}"));
    assert_eq!(
        dropped_lines(input),
        vec![
            ("import-attribute-dropped".to_string(), 2),
            ("import-attribute-dropped".to_string(), 3),
        ]
    );
}
