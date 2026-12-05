//! C2-W-055, C2-W-056: the label of a definition keeps its key (carve#7496, CC-2872 to CC-2876).

use carve::api::{self, Carve, ImportFormat, ImportOptions, LossOptions, Options, WriteOptions};
use serde_json::Value;

fn written(source: &str) -> (Value, String) {
    let carve = Carve::new();
    let tree = carve.parse(source, &Options::default()).unwrap();
    let result = carve
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    assert!(result.diagnostics.is_empty(), "{source:?}");
    (shape(&api::encode_tree(&tree)), result.output)
}

/// The tree without its source positions.
fn shape(tree: &str) -> Value {
    fn strip(value: &mut Value) {
        match value {
            Value::Object(map) => {
                map.retain(|key, _| key != "pos" && key != "srcByteLength");
                map.values_mut().for_each(strip);
            }
            Value::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let mut value = serde_json::from_str(tree).unwrap();
    strip(&mut value);
    value
}

#[test]
fn definition_labels_are_returned_unchanged() {
    for source in [
        "[t][ ^x]\n\n[ ^x]: /o\n",
        "![t][ ^x]\n\n{.c}\n[ ^x]: /o \"T\"\n",
        "[ ^x][]\n\n[ ^x]: /o\n",
        "[t][ @x]\n\n[@x]: /o\n",
        "[t][a\\ ]\n\n[a\\ ]: /o\n",
        "[t][ ^x\\ ]\n\n[ ^x\\ ]: /o\n",
        "[t][a\\\\]\n\n[a\\\\]: /o\n",
        "x[^a\\ ]\n\n[^a\\ ]: n\n",
        "x[^a\\\\]\n\n[^a\\\\]: n\n",
    ] {
        assert_eq!(
            Carve::new()
                .format(source, &carve::api::FormatOptions::default())
                .unwrap(),
            source
        );
    }
}

#[test]
fn every_key_a_label_can_hold_keeps_its_tree() {
    let atoms = ["^", "\\", "x", " "];
    for a in atoms {
        for b in atoms {
            for c in atoms {
                for key in [format!("{a}{b}{c}"), format!(" {a}{b}{c} ")] {
                    for source in [
                        format!("[t][{key}]\n\n[{key}]: /o\n"),
                        format!("x[^{key}]\n\n[^{key}]: n\n"),
                    ] {
                        let (tree, output) = written(&source);
                        assert_eq!(written(&output).0, tree, "{source:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn html_references_import_with_their_definition() {
    for (html, expected) in [
        (
            "<p><a href=\"/o\" data-carve-ref=\"^x\">t</a></p>",
            "[t][ ^x]\n\n[ ^x]: /o\n",
        ),
        (
            "<p>a <img src=\"/o\" alt=\"t\" data-carve-ref=\"^x\"></p>",
            "a ![t][ ^x]\n\n[ ^x]: /o\n",
        ),
        (
            "<p><a href=\"/o\" data-carve-ref=\"a\\\">t</a></p>",
            "[t][a\\ ]\n\n[a\\ ]: /o\n",
        ),
    ] {
        let result = Carve::new()
            .import_from(
                html,
                ImportFormat::Html,
                &ImportOptions::default(),
                &LossOptions::default(),
            )
            .unwrap();
        assert_eq!(result.source, expected);
        assert!(result.diagnostics.is_empty(), "{html}");
    }
}
