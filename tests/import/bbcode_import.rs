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

fn nested_bold(depth: usize) -> Result<api::Imported, Error> {
    let mut options = ImportOptions::default();
    options.from = ImportFormat::Bbcode;
    let input = format!("{}x{}", "[b]".repeat(depth), "[/b]".repeat(depth));
    api::import_document(&input, &options)
}

#[test]
fn nesting_is_bounded_before_recursive_conversion() {
    for depth in [617, 40_000] {
        assert!(matches!(nested_bold(depth), Err(Error::ImportInput { .. })));
    }
}

#[test]
fn deep_nesting_needs_no_more_than_the_default_thread_stack() {
    let thread = std::thread::Builder::new().stack_size(2 * 1024 * 1024);
    let import = || [129, 200].map(|depth| nested_bold(depth).map(|got| got.source));
    for source in thread.spawn(import).unwrap().join().unwrap() {
        assert!(source.unwrap().contains('x'));
    }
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
fn container_content_and_tag_values_follow_the_shared_cases() {
    let mut options = ImportOptions::default();
    options.from = ImportFormat::Bbcode;
    options.strict_losses = true;
    assert!(matches!(
        api::import_document("[spoiler=title]x[/spoiler]", &options),
        Err(Error::Render { .. })
    ));
    // test-bbcode-76a2572b9c, -f63e32b55d, -dd4d177f7c, -512fcc7602
    for input in [
        "[list]before[*]a[/list]",
        "[table]caption[tr][td]x[/td][/tr][/table]",
        "[youtube=playlist]abc[/youtube]",
        "[list=foo][*]a[/list]",
    ] {
        assert!(api::import_document(input, &options).is_ok(), "{input}");
    }
    let youtube = import("[youtube=playlist]abc[/youtube]");
    assert!(youtube.source.contains("watch?v=abc"), "{}", youtube.source);
    let list = import("[list=foo][*]a[/list]");
    assert!(list.source.starts_with(". a"), "{}", list.source);
    let before = import("[list]before[*]a[/list]");
    assert_eq!(before.source, "before\n\n- a\n");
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
                let readback = api::parse(&imported.source, &api::ParseOptions::default()).unwrap();
                // The import's provenance (carve-rs#5708) is document data the writer does not carry.
                let mut tree = semantic_tree(&imported.tree);
                let document = tree.as_object_mut().unwrap();
                document.remove("data");
                document.remove("extensions");
                assert_eq!(semantic_tree(&readback), tree, "{input}");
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
fn a_style_tag_value_imports_without_a_loss() {
    // test-bbcode-7a74fdba7a, -a10bdaac72
    let imported = import("[b=foo]x[/b]");
    assert!(
        imported.diagnostics.is_empty(),
        "{:?}",
        imported.diagnostics
    );
}

#[test]
fn unclosed_unknown_tag_keeps_its_content_and_reports_the_tag() {
    // test-bbcode-d7c7102d6e (carve-rs#5617, C2-T-077 unknownTag)
    let imported = import("[widget]x");
    assert_eq!(imported.source, "x\n");
    let codes: Vec<&str> = imported
        .diagnostics
        .iter()
        .map(|entry| entry.code.as_str())
        .collect();
    assert_eq!(codes, ["import-element-mapped"]);
}

#[test]
fn unknown_tags_are_transparent_around_known_tags() {
    for (input, carve, mapped) in [
        ("[b][widget]x[/b]", "*x*\n", 1),
        ("[widget][b]x[/widget][/b]", "*x*\n", 1),
        ("[widget][quote]x[/quote][/widget]", "> x\n", 1),
        ("[widget][widget]x[/widget]", "x\n", 2),
        ("a[/widget]b", "a[\\/widget]b\n", 0),
        ("[widget][b]x", "[b]x\n", 1),
        ("[b][widget]x", "\\[b]\\[widget]x\n", 0),
    ] {
        let imported = import(input);
        assert_eq!(imported.source, carve, "{input}");
        let count = imported
            .diagnostics
            .iter()
            .filter(|entry| entry.code.as_str() == "import-element-mapped")
            .count();
        assert_eq!(count, mapped, "{input}: {:?}", imported.diagnostics);
    }
}

#[test]
fn block_inside_table_cell_keeps_its_structure() {
    let imported = import("[table][tr][td][code]x[/code][/td][/tr][/table]");
    let tree = api::encode_tree(&imported.tree);
    assert!(tree.contains("\"type\":\"code_block\""), "{tree}");
}

#[test]
fn implicit_link_destination_is_its_plain_label() {
    // test-bbcode-123ccbc3c4
    let imported = import("[url][b]https://e.test[/b][/url]");
    assert_eq!(imported.source, "[https://e.test](https://e.test)\n");
}

#[test]
fn paragraph_edge_whitespace_imports_without_a_loss() {
    // test-bbcode-0466127fc5 and the other harvested cases ending in a line feed
    let imported = import("  hi  ");
    assert!(
        imported.diagnostics.is_empty(),
        "{:?}",
        imported.diagnostics
    );
    assert_eq!(imported.source, "hi\n");
}

#[test]
fn block_inside_inline_reports_structure_loss() {
    // carve#7833: the flattened block is reported as mapped, not dropped.
    let input = "[b][code]x[/code][/b]";
    let imported = import(input);
    assert!(
        imported
            .diagnostics
            .iter()
            .any(|entry| entry.code == "import-element-mapped")
    );
    let mut options = ImportOptions::default();
    options.from = ImportFormat::Bbcode;
    options.strict_losses = true;
    assert!(matches!(
        api::import_document(input, &options),
        Err(Error::Render { .. })
    ));
}

#[test]
fn mismatched_closer_reports_losses_from_recovered_tree() {
    for (input, source, expected_range) in [
        (
            "[quote][b][code]x[/code][/quote]",
            "> [b]\n>\n> ```\n> x\n> ```\n",
            None,
        ),
        (
            "[b][quote][code]x[/code][/b]",
            "*[quote]x*\n",
            Some((10, 16)),
        ),
    ] {
        let imported = import(input);
        assert_eq!(imported.source, source, "{input}");
        let mapped: Vec<_> = imported
            .diagnostics
            .iter()
            .filter(|entry| entry.code == "import-element-mapped")
            .collect();
        assert_eq!(
            mapped.len(),
            usize::from(expected_range.is_some()),
            "{input}"
        );
        if let Some((start, end)) = expected_range {
            let range = mapped[0].range.expect("mapped opener range");
            assert_eq!((range.start_offset, range.end_offset), (start, end));
            assert_eq!(mapped[0].foreign_type.as_deref(), Some("bbcode:code"));
        }
        let mut options = ImportOptions::default();
        options.from = ImportFormat::Bbcode;
        options.strict_losses = true;
        assert_eq!(
            api::import_document(input, &options).is_err(),
            expected_range.is_some(),
            "{input}"
        );
    }
}

#[test]
fn final_tree_keeps_mapped_losses_for_other_flattening_hosts() {
    for (input, start, end) in [
        ("[youtube][quote]abc[/quote][/youtube]", 9, 16),
        ("[img][quote]x.png[/quote][/img]", 5, 12),
        ("[table][tr][quote]x[/quote][td]v[/td][/tr][/table]", 11, 18),
    ] {
        let imported = import(input);
        let mapped: Vec<_> = imported
            .diagnostics
            .iter()
            .filter(|entry| entry.code == "import-element-mapped")
            .collect();
        assert_eq!(mapped.len(), 1, "{input}: {:?}", imported.diagnostics);
        let range = mapped[0].range.expect("mapped opener range");
        assert_eq!((range.start_offset, range.end_offset), (start, end));
        assert_eq!(mapped[0].foreign_type.as_deref(), Some("bbcode:quote"));
    }
}

#[test]
fn row_outsider_does_not_hide_flattened_descendant_loss() {
    let input = "[table][tr][quote][b][code]x[/code][/b][/quote][td]v[/td][/tr][/table]";
    let imported = import(input);
    let mapped: Vec<_> = imported
        .diagnostics
        .iter()
        .filter(|entry| entry.code == "import-element-mapped")
        .map(|entry| {
            let range = entry.range.expect("mapped opener range");
            (
                entry.foreign_type.as_deref(),
                range.start_offset,
                range.end_offset,
            )
        })
        .collect();
    assert_eq!(
        mapped,
        vec![
            (Some("bbcode:code"), 21, 27),
            (Some("bbcode:quote"), 11, 18)
        ]
    );
}

/// carve#7706, C2-T-077: an unclosed known opener stays literal with the tags it holds.
#[test]
fn unclosed_structure_keeps_nested_delimiters_literal() {
    for (input, source) in [
        ("[list][*]a", "\\[list]\\[*]a\n"),
        (
            "[table][tr][td]x[/td][/tr]",
            "\\[table]\\[tr]\\[td]x\\[/td]\\[\\/tr]\n",
        ),
        ("x[tr]y[/tr]", "x[tr]y[\\/tr]\n"),
        (
            "[b][color=red]x[/color]",
            "\\[b]\\[color=red]x\\[\\/color]\n",
        ),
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

#[test]
fn table_without_cells_makes_no_table() {
    for (input, source) in [
        ("[table][/table]", "\n"),
        ("[table][tr][/tr][/table]", "\n"),
        ("[table][tr][/tr][tr][/tr][/table]", "\n"),
        ("[quote][table][/table][/quote]", ">\n"),
        ("[list][*][table][tr][/tr][/table][/list]", "- %%\n"),
        ("[table][tr][td][table][/table][/td][/tr][/table]", "| |\n"),
        ("[table]x[tr][/tr][/table]", "x\n"),
    ] {
        let imported = import(input);
        let tree = api::encode_tree(&imported.tree);
        assert!(
            !tree.contains("\"type\":\"table\",\"children\":[]"),
            "{input}: {tree}"
        );
        assert_eq!(imported.source, source, "{input}");
        assert!(
            imported.diagnostics.is_empty(),
            "{input}: {:?}",
            imported.diagnostics
        );
    }
}

#[test]
fn empty_row_beside_a_cell_row_stays() {
    let imported = import("[table][tr][/tr][tr][td]a[/td][/tr][/table]");
    assert_eq!(imported.source, "||\n| a |\n");
}

#[test]
fn whitespace_of_the_written_html_is_not_reported() {
    let imported = import("[b]a\n\nb[/b]");
    assert_eq!(imported.source, "*a\nb*\n");
    assert!(
        imported.diagnostics.is_empty(),
        "{:?}",
        imported.diagnostics
    );
}

/// C2-T-077: a bracket that opens no marker is text, and only its closer ends a protected tag.
#[test]
fn a_literal_bracket_does_not_hide_the_next_marker() {
    for (input, source) in [
        (
            "[code]print(\"[\")[/code]\n[b]OK[/b]",
            "```\nprint(\"[\")\n```\n\n*OK*\n",
        ),
        (
            "[code]s = \"[a b\";[/code]\n\n[b]Next[/b]",
            "```\ns = \"[a b\";\n```\n\n*Next*\n",
        ),
        ("[c][b=[/c] [i]y[/i]", "`[b=` /y/\n"),
        ("a [ [b]x[/b] c", "a [ *x* c\n"),
        ("see [1 [b]x[/b]", "see [1 *x*\n"),
        ("[url http://x.org]t[/url]", "[t](http://x.org)\n"),
        ("[c]x[/c ] y", "`x` y\n"),
    ] {
        assert_eq!(import(input).source, source, "{input}");
    }
}
