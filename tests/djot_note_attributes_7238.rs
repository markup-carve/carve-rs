//! carve#7238: each dropped footnote-definition attribute block is reported
//! once at its own source line, wherever the definition sits (carve-js#6043).

use carve::api::json::call;
use serde_json::{Value, json};
use std::fmt::Write;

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

#[test]
fn reports_a_blank_separated_attribute_in_a_nested_note() {
    let input = "[^a]: a\n\n  {.c}\n\n  [^m]: m\n\nx[^m][^a]\n";
    assert_eq!(djot(input)["source"], "[^a]: a\n\n[^m]: m\n\nx[^m][^a]\n");
    assert_eq!(
        dropped_lines(input),
        [("import-attribute-dropped".into(), 3)]
    );
}

#[test]
fn reports_blank_separated_attributes_across_nested_note_variants() {
    let attributes = ["{.c}", "{#id}", "{key=value}", "{.a .b}", "{title=note}"];
    let mut checked = 0;
    for depth in 1..=5 {
        for blanks in 1..=4 {
            for attribute in attributes {
                for label in 0..10 {
                    let mut input = String::new();
                    for level in 0..depth {
                        write!(input, "{}[^n{level}]: n\n\n", "  ".repeat(level)).unwrap();
                    }
                    let indent = "  ".repeat(depth);
                    let source_line = depth * 2 + 1;
                    input.push_str(&indent);
                    input.push_str(attribute);
                    input.push('\n');
                    input.push_str(&"\n".repeat(blanks));
                    write!(input, "{indent}[^m{label}]: m\n\nx[^m{label}][^n0]\n").unwrap();
                    assert_eq!(
                        dropped_lines(&input),
                        [("import-attribute-dropped".into(), source_line as u64)],
                        "{input:?}"
                    );
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 1_000);
}
