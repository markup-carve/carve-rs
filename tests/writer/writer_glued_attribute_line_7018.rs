//! A consumed glued attribute line reports one brace line kind for its paragraph.

use carve::api::{Carve, FormatOptions, ParseOptions};
use serde_json::Value;
use std::fmt::Write as _;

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
fn glued_attribute_line_escapes_each_brace_line_of_the_paragraph() {
    let mut long_run = String::new();
    for i in 0..64 {
        write!(&mut long_run, "{{k{i}=v}}").unwrap();
    }
    let long_source = format!("\\{long_run}\n{{c}} y\n");
    let long_expected = format!("\\{long_run}\n\\{{c}} y\n");
    for normalize in [false, true] {
        let options = {
            let mut value = FormatOptions::default();
            value.normalize = normalize;
            value
        };
        for (source, expected) in [
            ("\\{a}{b}\n{c} y\n", "\\{a}{b}\n\\{c} y\n"),
            ("\\{.a}{b}\n{c} y\n", "\\{.a}{b}\n\\{c} y\n"),
            (
                "\\{.a}{b}\n\\{.c}{d}\n{e} x\n",
                "\\{.a}{b}\n\\{.c}{d}\n\\{e} x\n",
            ),
            ("\\{foo}{bar}\n{c} y\n", "\\{foo}{bar}\n\\{c} y\n"),
            (
                "\\{a}{b}{c}\n{d} y\n{e} z\n",
                "\\{a}{b}{c}\n\\{d} y\n\\{e} z\n",
            ),
            (long_source.as_str(), long_expected.as_str()),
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
