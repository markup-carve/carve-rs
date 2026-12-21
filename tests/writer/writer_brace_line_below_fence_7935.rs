//! C2-W-088, C2-W-125: a line-start brace below an escaped fence keeps its escape where the bare parse claims the line.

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
fn claimed_brace_line_keeps_its_escape() {
    assert_formats(&[
        ("x\n\\:::\n\\{#id}\n", "x\n\\:::\n\\{#id}\n"),
        ("x\n\\:::\n\\{.c}\nv\n", "x\n\\:::\n\\{.c}\nv\n"),
        ("> x\n> \\:::\n> \\{#id}\n", "> x\n> \\:::\n> \\{#id}\n"),
        (
            "- x\n  \\:::\n  \\{.c}\n  v\n",
            "- x\n  \\:::\n  \\{.c}\n  v\n",
        ),
        (
            "x\n\\::: c\n\\:::\n\\{#id}\n",
            "x\n\\::: c\n\\:::\n\\{#id}\n",
        ),
        (
            "x\n\\::: c\n\\:::\n\\{.c}\nv\n",
            "x\n\\::: c\n\\:::\n\\{.c}\nv\n",
        ),
        ("x\n\\:::\n\\+\n", "x\n\\:::\n\\+\n"),
    ]);
}

#[test]
fn unclaimed_brace_line_stays_bare_unless_it_warns() {
    assert_formats(&[
        ("x\n\\:::\n\\{.c}\n", "x\n\\:::\n{.c}\n"),
        ("> x\n> \\:::\n> \\{.c}\n", "> x\n> \\:::\n> {.c}\n"),
        ("x\n\\:::\n\\{.c\n", "x\n\\:::\n\\{.c\n"),
        ("x\n\\::: c\n\\:::\n\\{.c}\n", "x\n\\::: c\n\\:::\n{.c}\n"),
        ("> x\n> \\:::\n> [a]: /u\n", "> x\n> \\:::\n> [a]: /u\n"),
    ]);
}
