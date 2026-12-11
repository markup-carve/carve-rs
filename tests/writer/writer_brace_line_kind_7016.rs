//! C2-W-088: a consumed attribute line reports the brace line kind for its whole paragraph.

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

#[test]
fn consumed_attribute_line_escapes_each_brace_line_of_the_paragraph() {
    for normalize in [false, true] {
        let options = {
            let mut value = FormatOptions::default();
            value.normalize = normalize;
            value
        };
        for (source, expected) in [
            ("\\{a}\n{b} y\n", "\\{a}\n\\{b} y\n"),
            (
                "^[\\] [^](u)\n\n\\{a}\n{b} y\n",
                "^[\\] [^](u)\n\n\\{a}\n\\{b} y\n",
            ),
            ("\\{a}\n{.b} y\n", "\\{a}\n\\{.b} y\n"),
        ] {
            let result = Carve::new()
                .format_with_diagnostics(source, &options)
                .unwrap();
            assert!(
                result.diagnostics.is_empty(),
                "{source:?}: {:?}",
                result.diagnostics
            );
            assert_eq!(result.source, expected, "{source:?}");
            assert_eq!(shape(&result.source), shape(source), "{source:?}");
            let again = Carve::new()
                .format_with_diagnostics(&result.source, &options)
                .unwrap();
            assert_eq!(again.source, expected, "{source:?}");
        }
    }
}
