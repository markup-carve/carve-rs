//! Inline mark and brace candidates of carve-rs#5728, as carve-js: a group whose leaf content cannot keep a lazy
//! line takes its whole authored source (C2-W-088), a comparison does not realign across a line feed whose
//! container prefix stands between the offsets, and a repair behind a reported opener stays in the bulk candidate.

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
fn a_lazy_line_keeps_the_authored_block() {
    assert_formats(&[(
        "> {/{\\/*/{--{/`\n  >`}-}/}\n",
        "> {/{\\/*/{--{/`\n  >`}-}/}\n",
    )]);
}

#[test]
fn a_quoted_line_feed_stops_the_realignment() {
    assert_formats(&[(
        ">  {/{#\\*/{--*{/`\n>  >`-}-/}\n",
        "> {/{#\\*\\/{-\\-*\\{/`\n> >`-}-/}\n",
    )]);
}

#[test]
fn a_repair_behind_a_reported_opener_stays() {
    assert_formats(&[(
        "{/{-\\*/{-*{/`\n>`-}-}/\\\n",
        "{/{-\\*/{-\\*{/`\n>`-}-}\\/\\\n",
    )]);
}
