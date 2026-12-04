use carve::api::{EncodeOptions, ImportOptions, encode_tree_with, import_document};

#[test]
fn mathml_fallback_normalizes_line_edges_at_the_text_node() {
    let result = import_document("<math><mi>c \nd</mi></math>", &ImportOptions::default()).unwrap();
    assert_eq!(result.source, "c\nd\n");
    let tree: serde_json::Value = serde_json::from_str(&encode_tree_with(&result.tree, {
        let mut value = EncodeOptions::default();
        value.positions = false;
        value
    }))
    .unwrap();
    assert_eq!(
        tree["children"],
        serde_json::json!([{
            "type": "paragraph",
            "children": [
                { "type": "text", "value": "c" },
                { "type": "soft_break" },
                { "type": "text", "value": "d" }
            ]
        }])
    );
    let entries: Vec<_> = result
        .diagnostics
        .iter()
        .map(|entry| {
            let range = entry.range.as_ref().unwrap();
            (
                entry.code.as_str(),
                entry.foreign_type.as_deref().unwrap(),
                range.start_offset,
                range.end_offset,
            )
        })
        .collect();
    assert_eq!(
        entries,
        [
            ("import-element-mapped", "math", 0, 26),
            ("import-whitespace-normalized", "#text", 10, 14),
        ]
    );
}

#[test]
fn mathml_fallback_normalizes_1000_nested_variants() {
    for depth in 0..10 {
        for before in 0..10 {
            for after in 0..10 {
                let input = format!(
                    "<math>{}<mi>c{}\n{}d</mi>{}</math>",
                    "<mrow>".repeat(depth),
                    " ".repeat(before),
                    "\t".repeat(after),
                    "</mrow>".repeat(depth)
                );
                let result = import_document(&input, &ImportOptions::default()).unwrap();
                assert_eq!(result.source, "c\nd\n", "{input:?}");
                let codes: Vec<_> = result.diagnostics.iter().map(|d| d.code.as_str()).collect();
                let expected: &[&str] = if before > 0 || after > 0 {
                    &["import-element-mapped", "import-whitespace-normalized"]
                } else {
                    &["import-element-mapped"]
                };
                assert_eq!(codes, expected, "{input:?}");
            }
        }
    }
}

#[test]
fn adjacent_mathml_text_nodes_keep_the_changed_source() {
    let input = "<math><mi>c </mi><mo>\nd</mo></math>";
    let result = import_document(input, &ImportOptions::default()).unwrap();
    assert_eq!(result.source, "c\nd\n");
    let whitespace = result
        .diagnostics
        .iter()
        .find(|entry| entry.code == "import-whitespace-normalized")
        .unwrap();
    assert_eq!(whitespace.foreign_type.as_deref(), Some("#text"));
    let range = whitespace.range.as_ref().unwrap();
    assert_eq!((range.start_offset, range.end_offset), (10, 12));
}
