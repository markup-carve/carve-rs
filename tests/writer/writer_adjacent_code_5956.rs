use carve::api::{self, Carve, WriteOptions};

#[test]
fn absorbed_separator_text_reports_every_original_path_8230() {
    let json = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"code","value":""},{"type":"code","value":""},{"type":"text","value":"x"},{"type":"code","value":""}]}]}"#;
    let tree = api::decode_tree(json, &api::TreeReadOptions::default()).expect("tree");
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("write");
    let losses: Vec<_> = result
        .diagnostics
        .iter()
        .map(|entry| format!("{} {}", entry.code, entry.path.as_deref().unwrap_or("")))
        .collect();
    assert_eq!(result.source, "``x``\n");
    assert_eq!(
        losses,
        [
            "field-unspellable /children/0/children/0/value",
            "structure-unspellable /children/0/children/1",
            "structure-unspellable /children/0/children/2",
            "structure-unspellable /children/0/children/3",
        ]
    );
}

#[test]
fn hard_break_separates_empty_code_runs_8231() {
    let json = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"code","value":"","attrs":{"classes":["a"]}},{"type":"code","value":""},{"type":"hard_break"},{"type":"code","value":"","attrs":{"classes":["b"]}},{"type":"code","value":""}]}]}"#;
    let tree = api::decode_tree(json, &api::TreeReadOptions::default()).expect("tree");
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("write");
    let losses: Vec<_> = result
        .diagnostics
        .iter()
        .map(|entry| format!("{} {}", entry.code, entry.path.as_deref().unwrap_or("")))
        .collect();
    assert_eq!(result.source, "``{.a}``\\\n``{.b}``\n");
    assert_eq!(
        losses,
        [
            "field-unspellable /children/0/children/0/attrs",
            "field-unspellable /children/0/children/0/value",
            "structure-unspellable /children/0/children/1",
            "field-unspellable /children/0/children/3/attrs",
            "field-unspellable /children/0/children/3/value",
            "structure-unspellable /children/0/children/4",
        ]
    );
}

#[test]
fn swallowed_hard_break_keeps_first_code_attribute_loss() {
    let json = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"code","value":"","attrs":{"classes":["c"]}},{"type":"hard_break"},{"type":"code","value":"","attrs":{"classes":["c"]}}]}]}"#;
    let tree = api::decode_tree(json, &api::TreeReadOptions::default()).expect("tree");
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("write");
    assert!(
        result
            .diagnostics
            .iter()
            .any(|entry| entry.path.as_deref() == Some("/children/0/children/0/attrs"))
    );
}

#[test]
fn synthetic_text_after_hard_break_does_not_lose_later_code() {
    let json = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"hard_break"},{"type":"code","value":"","attrs":{"classes":["c"]}},{"type":"code","value":"x"},{"type":"code","value":""}]}]}"#;
    let tree = api::decode_tree(json, &api::TreeReadOptions::default()).expect("tree");
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("write");
    assert!(
        !result
            .diagnostics
            .iter()
            .any(|entry| entry.code == "structure-unspellable"
                && entry.path.as_deref() == Some("/children/0/children/2"))
    );
}

#[test]
fn code_that_acquires_readback_attributes_reports_its_node() {
    let json = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"code","value":""},{"type":"hard_break"},{"type":"code","value":"x"},{"type":"code","value":"","attrs":{"classes":["a"]}}]}]}"#;
    let tree = api::decode_tree(json, &api::TreeReadOptions::default()).expect("tree");
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("write");
    assert!(
        result
            .diagnostics
            .iter()
            .any(|entry| entry.code == "structure-unspellable"
                && entry.path.as_deref() == Some("/children/0/children/2"))
    );
}

#[test]
fn generated_text_and_hard_break_runs_keep_original_paths() {
    for seed in 0..1000 {
        let left = 2 + seed % 3;
        let right = 1 + seed % 3;
        let mut nodes = Vec::new();
        for at in 0..left {
            let attrs = if seed % 2 == 1 && at == 0 {
                format!(r#","attrs":{{"classes":["a{seed}"]}}"#)
            } else {
                String::new()
            };
            nodes.push(format!(r#"{{"type":"code","value":""{attrs}}}"#));
        }
        nodes.push(if seed % 2 == 0 {
            format!(r#"{{"type":"text","value":"x{seed}"}}"#)
        } else {
            r#"{"type":"hard_break"}"#.to_owned()
        });
        for at in 0..right + seed % 2 {
            let attrs = if seed % 2 == 1 && at == 0 {
                format!(r#","attrs":{{"classes":["b{seed}"]}}"#)
            } else {
                String::new()
            };
            nodes.push(format!(r#"{{"type":"code","value":""{attrs}}}"#));
        }
        let json = format!(
            r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":[{}]}}]}}"#,
            nodes.join(",")
        );
        let tree = api::decode_tree(&json, &api::TreeReadOptions::default()).expect("tree");
        let result = Carve::new()
            .write_with_diagnostics(&tree, &WriteOptions::default())
            .expect("write");
        let mut losses: Vec<_> = result
            .diagnostics
            .iter()
            .map(|entry| format!("{} {}", entry.code, entry.path.as_deref().unwrap_or("")))
            .collect();
        let mut expected = vec!["field-unspellable /children/0/children/0/value".to_owned()];
        if seed % 2 == 0 {
            for at in 1..nodes.len() {
                expected.push(format!("structure-unspellable /children/0/children/{at}"));
            }
        } else {
            expected.push("field-unspellable /children/0/children/0/attrs".to_owned());
            expected.push(format!(
                "field-unspellable /children/0/children/{}/attrs",
                left + 1
            ));
            expected.push(format!(
                "field-unspellable /children/0/children/{}/value",
                left + 1
            ));
            for at in 1..left {
                expected.push(format!("structure-unspellable /children/0/children/{at}"));
            }
            for at in left + 2..nodes.len() {
                expected.push(format!("structure-unspellable /children/0/children/{at}"));
            }
        }
        losses.sort();
        expected.sort();
        assert_eq!(losses, expected, "seed {seed}");
    }
}

#[test]
fn joined_code_reports_only_later_boundaries() {
    for (count, wrapper) in [(2, "paragraph"), (3, "paragraph"), (4, "paragraph")] {
        let children = (0..count)
            .map(|index| format!(r#"{{"type":"code","value":"{index}"}}"#))
            .collect::<Vec<_>>()
            .join(",");
        let json = format!(
            r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"{wrapper}","children":[{children}]}}]}}"#
        );
        let tree = api::decode_tree(&json, &api::TreeReadOptions::default()).expect("tree");
        let result = Carve::new()
            .write_with_diagnostics(&tree, &WriteOptions::default())
            .expect("written");
        let actual: Vec<_> = result
            .diagnostics
            .iter()
            .map(|entry| (entry.code.as_str(), entry.path.as_deref().unwrap_or("")))
            .collect();
        let expected: Vec<_> = (1..count)
            .map(|index| {
                (
                    "structure-unspellable",
                    format!("/children/0/children/{index}"),
                )
            })
            .collect();
        assert_eq!(
            actual,
            expected
                .iter()
                .map(|(code, path)| (*code, path.as_str()))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn joined_code_generated_siblings_keep_the_carrier() {
    for seed in 0..1000 {
        let count = seed % 4 + 2;
        let before = seed % 3 == 0;
        let after = seed % 5 == 0;
        let nested = seed % 2 == 0;
        let mut nodes = Vec::new();
        if before {
            nodes.push(r#"{"type":"text","value":"before "}"#.to_owned());
        }
        for index in 0..count {
            nodes.push(format!(r#"{{"type":"code","value":"v{seed}x{index}"}}"#));
        }
        if after {
            nodes.push(r#"{"type":"text","value":" after"}"#.to_owned());
        }
        let paragraph = format!(r#"{{"type":"paragraph","children":[{}]}}"#, nodes.join(","));
        let block = if nested {
            format!(r#"{{"type":"block_quote","children":[{paragraph}]}}"#)
        } else {
            paragraph
        };
        let json = format!(r#"{{"type":"document","astVersion":"3.0","children":[{block}]}}"#);
        let tree = api::decode_tree(&json, &api::TreeReadOptions::default()).expect("tree");
        let result = Carve::new()
            .write_with_diagnostics(&tree, &WriteOptions::default())
            .expect("written");
        let prefix = if nested {
            "/children/0/children/0/children"
        } else {
            "/children/0/children"
        };
        let expected: Vec<_> = (1..count)
            .map(|index| format!("{prefix}/{}", index + usize::from(before)))
            .collect();
        let actual: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|entry| entry.code == "structure-unspellable")
            .map(|entry| entry.path.as_deref().unwrap_or("").to_owned())
            .collect();
        assert_eq!(actual, expected, "seed {seed}");
    }
}

#[test]
fn empty_code_run_reports_each_unspellable_node() {
    let json = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"code","value":""},{"type":"code","value":""}]}]}"#;
    let tree = api::decode_tree(json, &api::TreeReadOptions::default()).expect("tree");
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("written");
    let paths: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|entry| entry.code == "structure-unspellable")
        .map(|entry| entry.path.as_deref().unwrap_or(""))
        .collect();
    assert_eq!(paths, ["/children/0/children/0", "/children/0/children/1"]);
}

#[test]
fn joined_code_with_blank_line_keeps_first_structure_loss() {
    let json = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"code","value":"\n"},{"type":"code","value":"\n"}]}]}"#;
    let tree = api::decode_tree(json, &api::TreeReadOptions::default()).expect("tree");
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("written");
    let paths: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|entry| entry.code == "structure-unspellable")
        .map(|entry| entry.path.as_deref().unwrap_or(""))
        .collect();
    assert_eq!(paths, ["/children/0/children/0", "/children/0/children/1"]);
}

#[test]
fn attributed_code_sets_a_new_join_boundary() {
    let cases = [
        (
            r#"[{"type":"code","value":"a","attrs":{"classes":["c"]}},{"type":"code","value":"b"},{"type":"code","value":"c"}]"#,
            vec!["/children/0/children/2"],
        ),
        (
            r#"[{"type":"code","value":""},{"type":"code","value":""},{"type":"code","value":"c","attrs":{"classes":["c"]}}]"#,
            vec!["/children/0/children/1", "/children/0/children/2"],
        ),
    ];
    for (children, expected) in cases {
        let json = format!(
            r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":{children}}}]}}"#
        );
        let tree = api::decode_tree(&json, &api::TreeReadOptions::default()).expect("tree");
        let result = Carve::new()
            .write_with_diagnostics(&tree, &WriteOptions::default())
            .expect("written");
        let paths: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|entry| entry.code == "structure-unspellable")
            .map(|entry| entry.path.as_deref().unwrap_or(""))
            .collect();
        assert_eq!(paths, expected, "{children}");
    }
}

#[test]
fn attributed_empty_code_loss_8210() {
    for (children, source, expected) in [
        (
            r#"{"type":"code","value":"","attrs":{"classes":["c"]}},{"type":"code","value":"a","attrs":{"classes":["c"]}}"#,
            "``{.c}`a`{.c}\n",
            vec!["structure-unspellable /children/0/children/0"],
        ),
        (
            r#"{"type":"code","value":"","attrs":{"classes":["c"]}},{"type":"code","value":"","attrs":{"classes":["c"]}}"#,
            "``{.c}``{.c}\n",
            vec![
                "field-unspellable /children/0/children/0/value",
                "field-unspellable /children/0/children/0/attrs",
                "structure-unspellable /children/0/children/1",
            ],
        ),
        (
            r#"{"type":"code","value":"a","attrs":{"classes":["c"]}},{"type":"code","value":""},{"type":"code","value":""}"#,
            "`a`{.c}``\n",
            vec![
                "structure-unspellable /children/0/children/1",
                "structure-unspellable /children/0/children/2",
            ],
        ),
        (
            r#"{"type":"code","value":"","attrs":{"classes":["c"]}},{"type":"code","value":""}"#,
            "``{.c}``\n",
            vec![
                "field-unspellable /children/0/children/0/attrs",
                "field-unspellable /children/0/children/0/value",
                "structure-unspellable /children/0/children/1",
            ],
        ),
        (
            r#"{"type":"code","value":"","attrs":{"classes":["c"]}},{"type":"code","value":""},{"type":"code","value":""}"#,
            "``{.c}``\n",
            vec![
                "field-unspellable /children/0/children/0/attrs",
                "field-unspellable /children/0/children/0/value",
                "structure-unspellable /children/0/children/1",
                "structure-unspellable /children/0/children/2",
            ],
        ),
    ] {
        let json = format!(
            r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":[{children}]}}]}}"#
        );
        let tree = api::decode_tree(&json, &api::TreeReadOptions::default()).expect("tree");
        let result = Carve::new()
            .write_with_diagnostics(&tree, &WriteOptions::default())
            .expect("write");
        let actual: Vec<_> = result
            .diagnostics
            .iter()
            .map(|entry| format!("{} {}", entry.code, entry.path.as_deref().unwrap_or("")))
            .collect();
        assert_eq!(result.source, source);
        assert_eq!(actual, expected);
    }
}

#[test]
fn attribute_suffix_value_stays_with_earlier_code() {
    let json = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"code","value":"","attrs":{"classes":["c"]}},{"type":"code","value":"","attrs":{"classes":["c"]}},{"type":"code","value":"{.c}"}]}]}"#;
    let tree = api::decode_tree(json, &api::TreeReadOptions::default()).expect("tree");
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("write");
    let losses: Vec<_> = result
        .diagnostics
        .iter()
        .map(|entry| format!("{} {}", entry.code, entry.path.as_deref().unwrap_or("")))
        .collect();
    assert!(losses.contains(&"field-unspellable /children/0/children/0/value".to_owned()));
    assert!(losses.contains(&"field-unspellable /children/0/children/0/attrs".to_owned()));
}

#[test]
fn longer_attributed_empty_code_run_8216() {
    let json = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"code","value":"","attrs":{"classes":["c"]}},{"type":"code","value":"","attrs":{"classes":["c"]}},{"type":"code","value":""}]}]}"#;
    let tree = api::decode_tree(json, &api::TreeReadOptions::default()).expect("tree");
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("write");
    let mut actual: Vec<_> = result
        .diagnostics
        .iter()
        .map(|entry| format!("{} {}", entry.code, entry.path.as_deref().unwrap_or("")))
        .collect();
    actual.sort();
    assert_eq!(result.source, "``{.c}``{.c}``\n");
    assert_eq!(
        actual,
        [
            "field-unspellable /children/0/children/0/attrs",
            "field-unspellable /children/0/children/0/value",
            "structure-unspellable /children/0/children/1",
            "structure-unspellable /children/0/children/2",
        ]
    );
}

#[test]
fn earlier_empty_block_does_not_shift_longer_code_losses_8216() {
    let json = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"text","value":""}]},{"type":"paragraph","children":[{"type":"code","value":"","attrs":{"classes":["c"]}},{"type":"code","value":"","attrs":{"classes":["c"]}},{"type":"code","value":"","pos":{"startLine":1,"endLine":1,"startColumn":9,"endColumn":11,"startOffset":8,"endOffset":10}}]}]}"#;
    let tree = api::decode_tree(json, &api::TreeReadOptions::default()).expect("tree");
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("write");
    let losses: Vec<_> = result
        .diagnostics
        .iter()
        .map(|entry| format!("{} {}", entry.code, entry.path.as_deref().unwrap_or("")))
        .collect();
    assert!(losses.contains(&"field-unspellable /children/1/children/0/value".to_string()));
    assert!(losses.contains(&"structure-unspellable /children/1/children/2".to_string()));
    assert!(!losses.contains(&"structure-unspellable /children/1/children/0".to_string()));
    let last = result
        .diagnostics
        .iter()
        .find(|entry| entry.path.as_deref() == Some("/children/1/children/2"))
        .expect("third code loss");
    assert_eq!(
        last.range
            .as_ref()
            .map(|range| (range.start_offset, range.end_offset)),
        Some((8, 10))
    );
}

#[test]
fn shifted_code_slot_is_not_reused_for_an_unrelated_run_8216() {
    let json = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"text","value":""}]},{"type":"paragraph","children":[{"type":"code","value":""},{"type":"code","value":""}]},{"type":"paragraph","children":[{"type":"code","value":"","attrs":{"classes":["c"]}},{"type":"code","value":"","attrs":{"classes":["c"]}}]}]}"#;
    let tree = api::decode_tree(json, &api::TreeReadOptions::default()).expect("tree");
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("write");
    let losses: Vec<_> = result
        .diagnostics
        .iter()
        .map(|entry| format!("{} {}", entry.code, entry.path.as_deref().unwrap_or("")))
        .collect();
    assert!(!losses.contains(&"field-unspellable /children/1/children/0/value".to_string()));
}

#[test]
fn text_between_empty_code_runs_keeps_its_value_6602() {
    let json = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"code","value":"","attrs":{"classes":["a"]}},{"type":"code","value":""},{"type":"text","value":"x0"},{"type":"code","value":"{.a}"}]}]}"#;
    let tree = api::decode_tree(json, &api::TreeReadOptions::default()).expect("tree");
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("write");
    let mut losses: Vec<_> = result
        .diagnostics
        .iter()
        .map(|entry| format!("{} {}", entry.code, entry.path.as_deref().unwrap_or("")))
        .collect();
    losses.sort();
    assert_eq!(result.source, "``{.a}``x0`{.a}`\n");
    assert_eq!(
        losses,
        [
            "field-unspellable /children/0/children/0/attrs",
            "field-unspellable /children/0/children/0/value",
            "structure-unspellable /children/0/children/1",
        ]
    );
}
