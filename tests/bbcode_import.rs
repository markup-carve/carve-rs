use carve::api::{self, Error, ImportFormat, ImportOptions};

fn semantic_tree(tree: &api::Tree) -> serde_json::Value {
    fn remove_positions(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(fields) => {
                for key in ["pos", "srcByteLength", "stages"] {
                    fields.remove(key);
                }
                for child in fields.values_mut() {
                    remove_positions(child);
                }
            }
            serde_json::Value::Array(items) => {
                for child in items {
                    remove_positions(child);
                }
            }
            _ => {}
        }
    }
    let mut value = serde_json::from_str(&api::encode_tree(tree)).unwrap();
    remove_positions(&mut value);
    value
}

fn import(input: &str) -> api::Imported {
    let mut options = ImportOptions::default();
    options.from = ImportFormat::Bbcode;
    api::import_document(input, &options).unwrap()
}

#[test]
fn basic_inline_bbcode_uses_common_import_result() {
    let imported = import("[b]bold[/b] [i]em[/i] [u]under[/u] [s]strike[/s]");
    let tree = api::encode_tree(&imported.tree);
    for kind in ["strong", "emphasis", "underline", "strike"] {
        assert!(tree.contains(&format!("\"type\":\"{kind}\"")), "{tree}");
    }
    assert!(!imported.source.is_empty());
}

#[test]
fn bbcode_stray_closer_is_literal_and_input_is_bounded() {
    let imported = import("a[/b]b");
    assert!(api::encode_tree(&imported.tree).contains("[/b]"));
    let mut options = ImportOptions::default();
    options.from = ImportFormat::Bbcode;
    assert!(api::import_document(&"x".repeat(262_145), &options).is_err());
}

#[test]
fn protected_code_keeps_nested_marks() {
    let imported = import("[code=js][b]x[/b][/code]");
    let tree = api::encode_tree(&imported.tree);
    assert!(tree.contains("[b]x[/b]"), "{tree}");
}

#[test]
fn list_and_table_use_native_structure() {
    let list = import("[list][*]a[*]b[/list]");
    let tree = api::encode_tree(&list.tree);
    assert!(tree.contains("\"type\":\"list\""), "{tree}");
    assert_eq!(tree.matches("\"type\":\"list_item\"").count(), 2, "{tree}");
    let table = import("[table][tr][th]H[/th][/tr][tr][td]x[/td][/tr][/table]");
    let tree = api::encode_tree(&table.tree);
    assert!(tree.contains("\"type\":\"table\""), "{tree}");
    assert!(table.source.contains("|= H"), "{}", table.source);
}

#[test]
fn alignment_tags_preserve_alignment_as_an_attribute() {
    for alignment in ["left", "center", "right"] {
        let input = format!("[{alignment}]x[/{alignment}]");
        let imported = import(&input);
        assert_eq!(
            imported.source,
            format!("{{align={alignment}}}\n:::\nx\n:::\n")
        );
    }
}

#[test]
fn whitespace_only_bbcode_has_no_whitespace_loss() {
    for input in ["\n", " \t\n", "\n\n"] {
        let imported = import(input);
        assert_eq!(imported.source, "\n");
        assert_eq!(
            imported.diagnostics.len(),
            0,
            "{input:?}: {:?}",
            imported.diagnostics
        );
    }
}

#[test]
fn strict_unknown_tag_and_html_only_options_refuse() {
    let mut options = ImportOptions::default();
    options.from = ImportFormat::Bbcode;
    options.strict_losses = true;
    assert!(matches!(
        api::import_document("[widget]x[/widget]", &options),
        Err(Error::Render { .. })
    ));
    options.strict_losses = false;
    options.raw_html = true;
    assert!(matches!(
        api::import_document("x", &options),
        Err(Error::Option { .. })
    ));
}

#[test]
fn multibyte_crossing_input_limit_is_refused() {
    let mut options = ImportOptions::default();
    options.from = ImportFormat::Bbcode;
    let input = format!("{}é", "\n".repeat(262_143));
    assert_eq!(input.len(), 262_145);
    assert!(matches!(
        api::import_document(&input, &options),
        Err(Error::ImportInput { .. })
    ));
}

#[test]
fn nesting_is_bounded_before_recursive_conversion() {
    let input = format!("{}x{}", "[b]".repeat(129), "[/b]".repeat(129));
    let mut options = ImportOptions::default();
    options.from = ImportFormat::Bbcode;
    assert!(matches!(
        api::import_document(&input, &options),
        Err(Error::ImportInput { .. })
    ));
}

#[test]
fn nested_lists_and_start_values_survive() {
    let nested = import("[list][*]a[list][*]b[/list][/list]");
    assert_eq!(
        api::encode_tree(&nested.tree)
            .matches("\"type\":\"list\"")
            .count(),
        2
    );
    let started = import("[list=5][*]a[/list]");
    let tree = api::encode_tree(&started.tree);
    assert!(
        tree.contains("\"start\":5") || started.source.contains('5'),
        "{tree}"
    );
}

#[test]
fn loss_ranges_use_original_offsets_and_youtube_ids_are_encoded() {
    let imported = import("a\r\n[color=red]x[/color]");
    let range = imported
        .diagnostics
        .iter()
        .find(|entry| entry.code == "import-attribute-dropped")
        .and_then(|entry| entry.range.as_ref())
        .unwrap();
    assert_eq!(range.start_offset, 3);
    let youtube = import("[youtube]abc&list=other[/youtube]");
    assert!(
        youtube.source.contains("abc%26list%3Dother"),
        "{}",
        youtube.source
    );
}

#[test]
fn rust_import_refuses_html_only_budgets() {
    let mut options = ImportOptions::default();
    options.from = ImportFormat::Bbcode;
    options.max_depth = Some(2);
    assert!(matches!(
        api::import_document("x", &options),
        Err(Error::Option { .. })
    ));
}

#[test]
fn discarded_container_content_and_metadata_are_reported() {
    let mut options = ImportOptions::default();
    options.from = ImportFormat::Bbcode;
    options.strict_losses = true;
    for input in [
        "[list]before[*]a[/list]",
        "[table]caption[tr][td]x[/td][/tr][/table]",
        "[spoiler=title]x[/spoiler]",
        "[youtube=playlist]abc[/youtube]",
        "[list=foo][*]a[/list]",
    ] {
        assert!(
            matches!(
                api::import_document(input, &options),
                Err(Error::Render { .. })
            ),
            "{input}"
        );
    }
    let youtube = import("[youtube=playlist]abc[/youtube]");
    assert!(youtube.source.contains("watch?v=abc"), "{}", youtube.source);
    let list = import("[list=foo][*]a[/list]");
    assert!(list.source.starts_with("- a"), "{}", list.source);
}

#[test]
fn one_thousand_loss_free_tag_variants_read_back() {
    let mut checked = 0;
    for tag in ["b", "i", "u", "s"] {
        for depth in 1..=5 {
            for number in 0..50 {
                let input = format!(
                    "{}value {number}{}",
                    format!("[{tag}]").repeat(depth),
                    format!("[/{tag}]").repeat(depth),
                );
                let imported = import(&input);
                assert!(
                    imported
                        .diagnostics
                        .iter()
                        .all(|entry| entry.channel.as_str() != "render-loss"),
                    "{input}"
                );
                let readback = api::parse(&imported.source, &api::Options::default()).unwrap();
                assert_eq!(
                    semantic_tree(&readback),
                    semantic_tree(&imported.tree),
                    "{input}"
                );
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 1_000);
}

#[test]
fn generated_html_losses_do_not_claim_bbcode_byte_ranges() {
    let input = "[url=javascript:alert(1)]x[/url]";
    let imported = import(input);
    assert!(
        imported
            .diagnostics
            .iter()
            .any(|entry| entry.code == "import-destination-denied")
    );
    assert!(imported.diagnostics.iter().all(|entry| {
        entry
            .range
            .as_ref()
            .is_none_or(|range| range.end_offset <= input.len())
    }));
}

#[test]
fn ignored_tag_values_are_reported() {
    let imported = import("[b=foo]x[/b]");
    assert!(
        imported
            .diagnostics
            .iter()
            .any(|entry| entry.code == "import-attribute-dropped")
    );
    let mut options = ImportOptions::default();
    options.from = ImportFormat::Bbcode;
    options.strict_losses = true;
    assert!(matches!(
        api::import_document("[b=foo]x[/b]", &options),
        Err(Error::Render { .. })
    ));
}

#[test]
fn unclosed_unknown_tag_remains_literal_without_loss() {
    let imported = import("[widget]x");
    assert!(imported.source.contains("[widget]x"), "{}", imported.source);
    assert!(
        imported
            .diagnostics
            .iter()
            .all(|entry| entry.channel.as_str() != "render-loss")
    );
}

#[test]
fn block_inside_table_cell_keeps_its_structure() {
    let imported = import("[table][tr][td][code]x[/code][/td][/tr][/table]");
    let tree = api::encode_tree(&imported.tree);
    assert!(tree.contains("\"type\":\"code_block\""), "{tree}");
}

#[test]
fn implicit_link_destination_keeps_formatted_label() {
    let imported = import("[url][b]https://e.test[/b][/url]");
    let tree = api::encode_tree(&imported.tree);
    assert!(tree.contains("\"type\":\"strong\""), "{tree}");
}

#[test]
fn paragraph_edge_whitespace_reports_import_loss() {
    let imported = import("  hi  ");
    assert!(
        imported
            .diagnostics
            .iter()
            .any(|entry| entry.code == "import-whitespace-normalized")
    );
    let mut options = ImportOptions::default();
    options.from = ImportFormat::Bbcode;
    options.strict_losses = true;
    assert!(matches!(
        api::import_document("  hi  ", &options),
        Err(Error::Render { .. })
    ));
}

#[test]
fn block_inside_inline_reports_structure_loss() {
    let input = "[b][code]x[/code][/b]";
    let imported = import(input);
    assert!(
        imported
            .diagnostics
            .iter()
            .any(|entry| entry.code == "import-element-dropped")
    );
    let mut options = ImportOptions::default();
    options.from = ImportFormat::Bbcode;
    options.strict_losses = true;
    assert!(matches!(
        api::import_document(input, &options),
        Err(Error::Render { .. })
    ));
}

/// carve#7706, C2-T-077: an unclosed known opener stays literal with the tags it holds.
#[test]
fn unclosed_structure_keeps_nested_delimiters_literal() {
    for (input, source) in [
        ("[list][*]a", "\\[list]\\[*]a\n"),
        (
            "[table][tr][td]x[/td][/tr]",
            "\\[table]\\[tr]\\[td]x\\[/td]\\[/tr]\n",
        ),
        ("x[tr]y[/tr]", "x[tr]y[/tr]\n"),
        ("[b][color=red]x[/color]", "\\[b]\\[color=red]x\\[/color]\n"),
    ] {
        let imported = import(input);
        assert_eq!(imported.source, source, "{input}");
        assert!(
            imported.diagnostics.is_empty(),
            "{input}: {:?}",
            imported.diagnostics
        );
    }
}

/// carve#7706: a closed child keeps its loss when its unmatched parent becomes literal.
#[test]
fn closed_child_loss_survives_a_literal_parent() {
    let imported = import("[quote][i][spoiler=secret]x[/spoiler][/quote]");
    assert!(
        imported.source.contains("::: spoiler"),
        "{}",
        imported.source
    );
    let codes: Vec<_> = imported
        .diagnostics
        .iter()
        .map(|entry| entry.code.as_str())
        .collect();
    assert!(codes.contains(&"import-attribute-dropped"), "{codes:?}");
}

/// carve#7705: a start the writer cannot spell keeps the list ordered and reports the opener.
#[test]
fn out_of_range_list_start_stays_ordered() {
    for input in [
        "[list=1000000000][*]a[/list]",
        "[list=999999999999][*]a[/list]",
    ] {
        let imported = import(input);
        assert_eq!(imported.source, ". a\n", "{input}");
        let opener = input.find(']').expect("an opener") + 1;
        assert!(
            imported.diagnostics.iter().any(|entry| {
                entry.code == "import-attribute-dropped"
                    && entry
                        .range
                        .is_some_and(|range| range.start_offset == 0 && range.end_offset == opener)
            }),
            "{input}: {:?}",
            imported.diagnostics
        );
    }
}
