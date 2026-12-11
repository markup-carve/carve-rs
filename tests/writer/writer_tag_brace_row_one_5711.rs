//! C2-W-125 row one escapes a brace glued before a tag on a later line, and a line-start brace the bare parse holds
//! as text reports no line kind (C2-W-088; carve-rs#5711, #5712, #5713, as carve-js#6451).

use carve::api::{Carve, FormatOptions, ParseOptions};
use serde_json::Value;

fn shape(source: &str) -> Value {
    fn strip(value: &mut Value) {
        match value {
            Value::Object(map) => {
                for key in ["pos", "srcByteLength", "stages"] {
                    map.remove(key);
                }
                map.values_mut().for_each(strip);
            }
            Value::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let tree = Carve::new()
        .parse(source, &ParseOptions::default())
        .unwrap();
    let mut value: Value = serde_json::from_str(&carve::api::encode_tree(&tree)).unwrap();
    strip(&mut value);
    value
}

fn assert_formats(cases: &[(&str, &str)]) {
    for &(source, expected) in cases {
        let result = Carve::new()
            .format_with_diagnostics(source, &FormatOptions::default())
            .unwrap();
        assert!(
            result.diagnostics.is_empty(),
            "{source:?}: {:?}",
            result.diagnostics
        );
        assert_eq!(result.source, expected, "{source:?}");
        assert_eq!(shape(&result.source), shape(source), "{source:?}");
    }
}

#[test]
fn row_one_reaches_a_tag_below_a_line_break() {
    assert_formats(&[
        (":\n\\{#id .c}\n\\::: c\n", "\\:\n\\{#id .c}\n\\::: c\n"),
        (
            "> :\n> \\{#id .c}\n> \\::: c\n",
            "> \\:\n> \\{#id .c}\n> \\::: c\n",
        ),
        (
            "- x\n  \\* * *\n  \\{#id .c}\n",
            "- x\n  \\* \\* *\n  \\{#id .c}\n",
        ),
        ("x\n\\- y\n\\{#id .c}\n", "x\n- y\n\\{#id .c}\n"),
        ("x\n\\# h\n\\{#id .c}\n", "x\n# h\n\\{#id .c}\n"),
        ("x\n\\{#id .c} z\n", "x\n\\{#id .c} z\n"),
    ]);
}

#[test]
fn a_continuing_name_keeps_its_other_repair() {
    assert_formats(&[
        ("x \\{#id}x\n", "x \\{#id}x\n"),
        ("x \\{#id.c}\n", "x {#id.c}\n"),
    ]);
}

#[test]
fn a_brace_the_parse_holds_as_text_reports_no_line_kind() {
    assert_formats(&[
        ("x\n\\:::\n\\{#i}\n\\{.d}\n", "x\n\\:::\n\\{#i}\n{.d}\n"),
        (
            "> x\n> \\:::\n> \\{#i}\n> \\{.d}\n",
            "> x\n> \\:::\n> \\{#i}\n> {.d}\n",
        ),
        (
            "- x\n  \\:::\n  \\{#i}\n  \\{.d}\n",
            "- x\n  \\:::\n  \\{#i}\n  {.d}\n",
        ),
        ("x\n\\::: c\n\\{#i}\n\\{.d}\n", "x\n\\::: c\n\\{#i}\n{.d}\n"),
        // The tag line's brace takes the row-one backslash, which gives no kind, so the text brace below stays
        // bare (C2-W-088, carve-js main).
        ("x\n\\:::\n\\{#i}\n\\{.d} z\n", "x\n\\:::\n\\{#i}\n{.d} z\n"),
    ]);
}

/// carve-rs#5709: row one comes before row six on a later line too (C2-W-125, carve#7935 shape A), so the bulk
/// candidate with the colon line kind reads back (C2-W-088).
#[test]
fn row_one_wins_over_the_closer_below_a_line_break() {
    assert_formats(&[
        ("x\n\\{#id}\n", "x\n\\{#id}\n"),
        ("x\n\\{#id} y\n", "x\n\\{#id} y\n"),
        (":\n\\{#id}\n\\:::\n", "\\:\n\\{#id}\n\\:::\n"),
        (": x\n\\{#id}\n\\::: c\n", "\\: x\n\\{#id}\n\\::: c\n"),
        ("::\n\\{#id}\nx\n", "::\n\\{#id}\nx\n"),
        ("> :\n> \\{#id}\n> \\:::\n", "> \\:\n> \\{#id}\n> \\:::\n"),
        ("- :\n  \\{#id}\n  \\:::\n", "- \\:\n  \\{#id}\n  \\:::\n"),
        (
            ":::: d\n:\n\\{#id}\n\\:::\n::::\n",
            "::: d\n\\:\n\\{#id}\n\\:::\n:::\n",
        ),
    ]);
}

#[test]
fn spaced_tag_brace_on_a_later_paragraph_line_keeps_row_one_escape() {
    assert_formats(&[
        ("x\n\\{ #id}\n", "x\n\\{ #id}\n"),
        ("x\n\\{  #id}\n", "x\n\\{  #id}\n"),
        ("\\{ #id}\n", "\\{ #id}\n"),
        ("x \\{ #id}\n", "x \\{ #id}\n"),
        ("x\n\\{#id}\n", "x\n\\{#id}\n"),
        ("x\n\\{ #id }\n", "x\n\\{ #id }\n"),
        ("x\n\\{ #id}\n- v\n", "x\n\\{ #id}\n- v\n"),
        ("x\n\\{ #id}\n# h\n", "x\n\\{ #id}\n# h\n"),
        ("> x\n> \\{ #id}\n", "> x\n> \\{ #id}\n"),
        ("- x\n  \\{ #id}\n", "- x\n  \\{ #id}\n"),
    ]);
}
