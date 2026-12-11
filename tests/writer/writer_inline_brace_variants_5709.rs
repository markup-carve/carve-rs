//! Inline mark and brace candidates of carve-rs#5709: C2-W-069 braces an emphasis or strong whose bare closer a mark
//! in a nested span's text would pair with, and C2-W-125 row one escapes the last opening brace inside the content of
//! a missing pair (as carve-js).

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
        assert_eq!(result.source, expected, "{source:?}");
        assert_eq!(shape(&result.source), shape(source), "{source:?}");
    }
}

#[test]
fn a_mark_in_a_nested_span_braces_the_pair() {
    assert_formats(&[
        ("{/{-a/-}/}\n", "{/{-a/-}/}\n"),
        ("{/{-a*/-}/}\n", "{/{-a*/-}/}\n"),
        ("{/{-a/-}x/}\n", "{/{-a/-}x/}\n"),
        ("{/x{-a*/-}/}\n", "{/x{-a*/-}/}\n"),
        ("{/{-a/b-}/}\n", "/{-a/b-}/\n"),
        (
            " {/{-\\*/{--*{/`\n >`-}-}/}\n",
            "{/{-\\*/{-\\-\\*{/`\n>`-}-}/}\n",
        ),
    ]);
}

#[test]
fn row_one_escapes_the_last_opening_brace_in_a_missing_pair() {
    assert_formats(&[
        (
            "{/{\\/*/{--*{/`\n>`/}-}/}\n",
            "{/\\{\\/*/\\{--*{/`\n>`/}-}/}\n",
        ),
        (
            " ::{*: |\n *[{*`\\*<a:b>*[\n",
            "::{\\*: |\n{*[\\{*`\\*<a:b>*}[\n",
        ),
    ]);
}
