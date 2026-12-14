use carve::api::{Carve, TreeReadOptions, WriteOptions, decode_tree};

fn write(value: &str, list: bool) -> (String, Vec<(String, String)>) {
    let paragraph = serde_json::json!({"type":"paragraph","children":[
        {"type":"text","value":"a"}, {"type":"soft_break"},
        {"type":"text","value":"1. "}, {"type":"code","value":value}
    ]});
    let block = if list {
        serde_json::json!({"type":"list","marker":{"kind":"bullet","char":"-"},
            "spacing":"tight","children":[{"type":"list_item","children":[paragraph]}]})
    } else {
        paragraph
    };
    let tree = decode_tree(
        &serde_json::json!({"type":"document","astVersion":"3.0",
        "children":[block]})
        .to_string(),
        &TreeReadOptions::default(),
    )
    .expect("valid writer fixture");
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("valid writer fixture");
    let losses = result
        .diagnostics
        .iter()
        .map(|entry| {
            (
                entry.code.to_string(),
                entry.path.clone().unwrap_or_default(),
            )
        })
        .collect();
    (result.source, losses)
}

#[test]
fn ruled_code_value_keeps_the_node_and_the_list() {
    let (source, losses) = write("\n1. ", true);
    assert_eq!(source, "- a\n  1\\. ` 1. `\n");
    assert_eq!(
        losses,
        [(
            "field-unspellable".into(),
            "/children/0/children/0/children/0/children/3/value".into()
        )]
    );
}

#[test]
fn adjacent_text_before_code_uses_the_normalized_readback_path() {
    let tree = decode_tree(
        &serde_json::json!({"type":"document","astVersion":"3.0","children":[
            {"type":"list","marker":{"kind":"bullet","char":"-"},"spacing":"tight",
             "children":[{"type":"list_item","children":[{"type":"paragraph","children":[
                {"type":"text","value":"a"},{"type":"text","value":"b"},
                {"type":"soft_break"},{"type":"text","value":"1. "},
                {"type":"code","value":"\n1. "}
             ]}]}]}
        ]})
        .to_string(),
        &TreeReadOptions::default(),
    )
    .expect("valid writer fixture");
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("valid writer fixture");
    assert_eq!(result.source, "- ab\n  1\\. ` 1. `\n");
    assert_eq!(result.diagnostics.len(), 1);
    assert_eq!(result.diagnostics[0].code, "field-unspellable");
    assert_eq!(
        result.diagnostics[0].path.as_deref(),
        Some("/children/0/children/0/children/0/children/4/value")
    );
}

#[test]
fn preserves_safe_breaks_and_repairs_only_unsafe_ones() {
    let (source, losses) = write("first\nsecond\n1. ", true);
    assert_eq!(source, "- a\n  1\\. `first\n  second 1. `\n");
    assert_eq!(losses.len(), 1);
    assert_eq!(losses[0].0, "field-unspellable");
    let (source, losses) = write("\n1. ", false);
    assert_eq!(source, "a\n1. `\n1. `\n");
    assert!(losses.is_empty());
}

#[test]
fn a_failed_batch_still_restores_its_safe_breaks() {
    let value = format!("{}1. ", "safe\n".repeat(33));
    let (source, losses) = write(&value, true);
    assert_eq!(source.matches("\n  safe").count(), 32, "{source:?}");
    assert!(source.ends_with("\n  safe 1. `\n"), "{source:?}");
    assert_eq!(losses.len(), 1);
    assert_eq!(losses[0].0, "field-unspellable");
}

#[test]
fn padded_backtick_before_marker_keeps_the_earlier_break() {
    let (source, losses) = write("x\n``` \n1. ", false);
    assert_eq!(source, "a\n1. `x\n```  1. `\n");
    assert_eq!(
        losses,
        [(
            "field-unspellable".into(),
            "/children/0/children/3/value".into()
        )]
    );
}

#[test]
fn trimming_backtick_padding_still_reports_a_value_loss() {
    let (source, losses) = write("x\nfoo` \nokay", true);
    assert!(source.contains("foo`\n  okay"), "{source:?}");
    assert_eq!(
        losses,
        [(
            "field-unspellable".into(),
            "/children/0/children/0/children/0/children/3/value".into()
        )]
    );
}

#[test]
fn a_healthy_code_value_is_not_selected_by_a_sibling_loss() {
    let safe = format!("{}tail", "safe\n".repeat(70));
    let tree = decode_tree(
        &serde_json::json!({"type":"document","astVersion":"3.0","children":[
            {"type":"list","marker":{"kind":"bullet","char":"-"},"spacing":"loose",
             "children":[{"type":"list_item","children":[
                {"type":"paragraph","children":[{"type":"code","value":safe}]},
                {"type":"paragraph","children":[
                    {"type":"text","value":"a"},{"type":"soft_break"},
                    {"type":"text","value":"1. "},{"type":"code","value":"\n1. "}
                ]}
             ]}]}
        ]})
        .to_string(),
        &TreeReadOptions::default(),
    )
    .expect("valid writer fixture");
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("valid writer fixture");
    assert_eq!(result.source.matches("\n  safe").count(), 69);
    assert!(result.source.contains("\n  tail`\n"), "{:?}", result.source);
}

#[test]
fn a_long_unsafe_suffix_keeps_the_original_safe_prefix() {
    let value = format!("safe\ntail{}", "\n1. ".repeat(100));
    let (source, losses) = write(&value, true);
    assert!(source.contains("`safe\n  tail"), "{source:?}");
    assert!(source.ends_with("  1. `\n"), "{source:?}");
    assert_eq!(
        losses,
        [(
            "field-unspellable".into(),
            "/children/0/children/0/children/0/children/3/value".into()
        )]
    );
}

#[test]
fn a_long_unsafe_prefix_keeps_the_final_safe_break() {
    let value = format!("{}\nsafe", "\n1. x".repeat(100));
    let (source, losses) = write(&value, true);
    assert!(source.contains("\n  safe`"), "{source:?}");
    assert_eq!(
        losses,
        [(
            "field-unspellable".into(),
            "/children/0/children/0/children/0/children/3/value".into()
        )]
    );
}

#[test]
fn many_code_nodes_share_a_repair_probe() {
    for (value, fragment) in [
        ("\n1. ", "` 1. `"),
        ("first\nsafe\n1. ", "`first\n  safe 1. `"),
    ] {
        let items = (0..70)
            .map(|_| {
                serde_json::json!({"type":"list_item","children":[
                    {"type":"paragraph","children":[
                        {"type":"text","value":"a"},{"type":"soft_break"},
                        {"type":"text","value":"1. "},{"type":"code","value":value}
                    ]}
                ]})
            })
            .collect::<Vec<_>>();
        let tree = decode_tree(
            &serde_json::json!({"type":"document","astVersion":"3.0","children":[
                {"type":"list","marker":{"kind":"bullet","char":"-"},
                 "spacing":"tight","children":items}
            ]})
            .to_string(),
            &TreeReadOptions::default(),
        )
        .expect("valid writer fixture");
        let result = Carve::new()
            .write_with_diagnostics(&tree, &WriteOptions::default())
            .expect("valid writer fixture");
        assert_eq!(result.source.matches(fragment).count(), 70);
        assert_eq!(result.diagnostics.len(), 70);
        assert!(result.diagnostics.iter().all(|entry| {
            entry.code == "field-unspellable"
                && entry
                    .path
                    .as_deref()
                    .is_some_and(|path| path.ends_with("/value"))
        }));
    }
}

#[test]
fn an_unrepairable_sibling_does_not_block_the_ordered_marker_code() {
    let tree = decode_tree(
        &serde_json::json!({"type":"document","astVersion":"3.0","children":[
            {"type":"list","marker":{"kind":"bullet","char":"-"},"spacing":"tight",
             "children":[
                {"type":"list_item","children":[{"type":"paragraph","children":[
                    {"type":"code","value":" `x\nsafe"}]}]},
                {"type":"list_item","children":[{"type":"paragraph","children":[
                    {"type":"text","value":"a"},{"type":"soft_break"},
                    {"type":"text","value":"1. "},{"type":"code","value":"\n1. "}]}]}
             ]}
        ]})
        .to_string(),
        &TreeReadOptions::default(),
    )
    .expect("valid writer fixture");
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("valid writer fixture");
    assert!(
        result.source.ends_with("- a\n  1\\. ` 1. `\n"),
        "{:?}",
        result.source
    );
    assert!(result.diagnostics.iter().any(|entry| {
        entry.code == "field-unspellable"
            && entry.path.as_deref() == Some("/children/0/children/1/children/0/children/3/value")
    }));
    assert!(!result.diagnostics.iter().any(|entry| {
        entry.code == "structure-unspellable"
            && entry.path.as_deref() == Some("/children/0/children/1/children/0/children/3")
    }));
}

#[test]
fn pipe_cell_code_breaks_do_not_start_restore_probes() {
    let value = format!("x{}", "\n1. ".repeat(64));
    let tree = decode_tree(
        &serde_json::json!({"type":"document","astVersion":"3.0","children":[
            {"type":"table","columns":[{"type":"table_column"}],"children":[{"type":"table_body","children":[
                {"type":"table_row","children":[{"type":"table_cell","header":false,
                    "children":[{"type":"cell_paragraph","children":[
                        {"type":"text","value":"a "},{"type":"code","value":value}
                    ]}]}]}
            ]}]}
        ]})
        .to_string(),
        &TreeReadOptions::default(),
    )
    .expect("valid writer fixture");
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("valid writer fixture");
    assert_eq!(result.source.lines().count(), 1, "{:?}", result.source);
    assert!(result.source.starts_with("| a `x "), "{:?}", result.source);
    assert!(result.diagnostics.iter().any(|entry| {
        entry.code == "field-unspellable"
            && entry.path.as_deref()
                == Some("/children/0/children/0/children/0/children/0/children/0/children/1/value")
    }));
}

#[test]
fn code_in_a_title_slot_keeps_its_node() {
    let rows = [
        (
            serde_json::json!({"type":"div","title":[{"type":"text","value":"a "},
                {"type":"code","value":"x\n1. "}],"children":[{"type":"paragraph",
                "children":[{"type":"text","value":"body"}]}]}),
            "::: \"a `x 1. `\"\nbody\n:::\n",
        ),
        (
            serde_json::json!({"type":"admonition","kind":"note","title":[
                {"type":"text","value":"a "},{"type":"code","value":"x\n1. "}],
                "children":[{"type":"paragraph","children":[{"type":"text","value":"body"}]}]}),
            "::: note \"a `x 1. `\"\nbody\n:::\n",
        ),
    ];
    for (block, expected) in rows {
        let tree = decode_tree(
            &serde_json::json!({"type":"document","astVersion":"3.0","children":[block]})
                .to_string(),
            &TreeReadOptions::default(),
        )
        .expect("valid writer fixture");
        let result = Carve::new()
            .write_with_diagnostics(&tree, &WriteOptions::default())
            .expect("valid writer fixture");
        assert_eq!(result.source, expected);
        assert_eq!(result.diagnostics.len(), 1);
        assert_eq!(result.diagnostics[0].code, "field-unspellable");
        assert_eq!(
            result.diagnostics[0].path.as_deref(),
            Some("/children/0/title/1/value")
        );
    }
}

#[test]
fn adjacent_text_and_later_list_sibling_keep_the_code_node() {
    let tree = decode_tree(
        &serde_json::json!({"type":"document","astVersion":"3.0","children":[
            {"type":"list","marker":{"kind":"bullet","char":"-"},"spacing":"loose",
             "children":[{"type":"list_item","children":[
                {"type":"paragraph","children":[
                    {"type":"text","value":"x ` y"},{"type":"soft_break"},
                    {"type":"text","value":"1. "},{"type":"code","value":"x\n1. "}
                ]},
                {"type":"paragraph","children":[{"type":"text","value":"tail"}]}
             ]}]}
        ]})
        .to_string(),
        &TreeReadOptions::default(),
    )
    .expect("valid writer fixture");
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("valid writer fixture");
    assert_eq!(result.source, "- x \\` y\n  1\\. `x 1. `\n\n  tail\n");
    assert!(result.diagnostics.iter().any(|entry| {
        entry.code == "field-unspellable"
            && entry.path.as_deref() == Some("/children/0/children/0/children/0/children/3/value")
    }));
}

#[test]
fn repaired_loss_uses_its_code_range_and_document_order() {
    let tree = decode_tree(
        &serde_json::json!({"type":"document","astVersion":"3.0","children":[
            {"type":"list","marker":{"kind":"bullet","char":"-"},"spacing":"tight",
             "children":[{"type":"list_item","children":[{"type":"paragraph","children":[
                {"type":"text","value":"a"},{"type":"soft_break"},
                {"type":"text","value":"1. ","pos":{"startLine":2,"endLine":2,
                    "startColumn":3,"endColumn":6,"startOffset":10,"endOffset":13}},
                {"type":"code","value":"\n1. ","pos":{"startLine":2,"endLine":3,
                    "startColumn":6,"endColumn":7,"startOffset":20,"endOffset":25}}
             ]}]}]},
            {"type":"paragraph","children":[{"type":"code","value":" `x"}]}
        ]})
        .to_string(),
        &TreeReadOptions::default(),
    )
    .expect("valid writer fixture");
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("valid writer fixture");
    let paths: Vec<&str> = result
        .diagnostics
        .iter()
        .filter_map(|entry| entry.path.as_deref())
        .collect();
    let repaired = "/children/0/children/0/children/0/children/3/value";
    let later = "/children/1/children/0/value";
    let first = paths
        .iter()
        .position(|path| *path == repaired)
        .expect("repaired loss");
    let second = paths
        .iter()
        .position(|path| *path == later)
        .expect("later loss");
    assert!(first < second, "{paths:?}");
    let range = result
        .diagnostics
        .get(first)
        .and_then(|entry| entry.range)
        .expect("code range");
    assert_eq!((range.start_offset, range.end_offset), (20, 25));
}
