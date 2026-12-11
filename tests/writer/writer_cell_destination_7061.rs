use carve::api::{Carve, ParseOptions, WriteOptions};

fn semantic_tree(tree: &carve::api::Tree) -> serde_json::Value {
    fn strip(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(map) => {
                for key in ["pos", "srcByteLength", "stages"] {
                    map.remove(key);
                }
                for child in map.values_mut() {
                    strip(child);
                }
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    strip(item);
                }
            }
            _ => {}
        }
    }
    let mut value = serde_json::from_str(&carve::api::encode_tree(tree)).unwrap();
    strip(&mut value);
    value
}

/// Port of carve-php 0.1.18 `tests/DeepCheckInlineRulingsTest.php::testTheFormatterKeepsACellDestination`.
#[test]
fn table_link_destination_preserves_literal_backslash_before_pipe() {
    let carve = Carve::new();
    let write = WriteOptions::default();
    for backslashes in [3, 5] {
        let source = format!("| [x](/a{}|b) |\n", "\\".repeat(backslashes));
        let tree = carve.parse(&source, &ParseOptions::default()).unwrap();
        assert_eq!(carve.write(&tree, &write).unwrap(), source);
        assert_eq!(
            carve
                .format(&source, &carve::api::FormatOptions::default())
                .unwrap(),
            source
        );
    }
}

#[test]
fn table_destination_variants_read_back_without_loss() {
    let carve = Carve::new();
    let write = WriteOptions::default();
    for index in 0..500 {
        let slashes = "\\".repeat(if index % 2 == 0 { 3 } else { 5 });
        let link = format!("[label{index}](/p{index}{slashes}|tail{index})");
        let row = match index % 5 {
            0 => format!("| {link} |"),
            1 => format!("| left | {link} |"),
            2 => format!("| {link} | right |"),
            3 => format!("| before {link} after |"),
            _ => format!("| [other](u) | {link} | tail |"),
        };
        let source = format!("{row}\n");
        let tree = carve.parse(&source, &ParseOptions::default()).unwrap();
        let written = carve.write_with_diagnostics(&tree, &write).unwrap();
        assert!(
            written.diagnostics.is_empty(),
            "{source:?}: {:?}",
            written.diagnostics
        );
        let back = carve
            .parse(&written.source, &ParseOptions::default())
            .unwrap();
        assert_eq!(semantic_tree(&tree), semantic_tree(&back), "{source:?}");
        assert_eq!(
            carve
                .format(&written.source, &carve::api::FormatOptions::default())
                .unwrap(),
            written.source
        );
    }
}
