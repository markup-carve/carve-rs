//! Joined text loses its line prefix only once, even across node boundaries.

use crate::tree_losses::beside_the_list;
use carve::api::{Carve, Error, TreeReadOptions, WriteOptions, decode_tree};

fn check(
    pieces: &[&str],
    expected: &str,
    lost: &[usize],
) -> Result<(), Box<dyn std::error::Error>> {
    let children = pieces
        .iter()
        .map(serde_json::to_string)
        .map(|value| value.map(|encoded| format!(r#"{{"type":"text","value":{encoded}}}"#)))
        .collect::<Result<Vec<_>, _>>()?
        .join(",");
    let wire = format!(
        r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":[{children}]}}]}}"#
    );
    let tree = decode_tree(&wire, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert_eq!(result.source, expected);
    assert_eq!(result.diagnostics.len(), lost.len(), "{pieces:?}");
    for (entry, index) in result.diagnostics.iter().zip(lost) {
        assert_eq!(entry.code, "field-unspellable");
        assert_eq!(
            entry.path.as_ref(),
            Some(&format!("/children/0/children/{index}/value"))
        );
    }
    Ok(())
}

#[test]
fn report_only_pieces_with_lost_bytes() -> Result<(), Box<dyn std::error::Error>> {
    check(&[" a", " b"], " a b\n", &[0])?;
    check(&[" a", " b\r"], " a b\r\n", &[0, 1])?;
    check(&[" a", " b\r", ""], " a b\r\n", &[0, 1])?;
    check(&[" a", " b\r", " "], " a b\r\n", &[0, 1])?;
    check(&[" a", " b\r \t"], " a b\r\n", &[0, 1])?;
    check(&[" a", " b\r ", "\n"], " a b\r\n", &[0, 1, 2])?;
    check(&[" a", " "], " a\n", &[0])?;
    check(&[" ", " b", " c"], "  b c\n", &[0, 1])?;
    check(&["a\n", " b"], "a\n b\n", &[0, 1])?;
    check(&[" a", " b", "c\nd"], " a bc\nd\n", &[0, 2])
}

#[test]
fn a_delimiter_after_cr_preserves_it() -> Result<(), Error> {
    for following in [
        r#"{"type":"hard_break"},{"type":"text","value":"z"}"#,
        r#"{"type":"code","value":"\na"}"#,
    ] {
        let wire = format!(
            r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":[{{"type":"text","value":" a"}},{{"type":"text","value":" b\r"}},{following}]}}]}}"#
        );
        let tree = decode_tree(&wire, &TreeReadOptions::default())?;
        let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
        assert_eq!(result.diagnostics.len(), 1, "{:?}", result.diagnostics);
        assert_eq!(
            result.diagnostics.first().and_then(|d| d.path.as_deref()),
            Some("/children/0/children/0/value")
        );
    }
    Ok(())
}

#[test]
fn the_closing_delimiter_is_not_a_line_ending() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"strong","children":[{"type":"text","value":"a\nb"},{"type":"text","value":"word\r"}]}]}]}"#;
    let tree = decode_tree(wire, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert_eq!(result.source, "*a\nbword\r*\n");
    assert_eq!(result.diagnostics.len(), 1);
    assert_eq!(
        result.diagnostics.first().and_then(|d| d.path.as_deref()),
        Some("/children/0/children/0/children/0/value")
    );
    Ok(())
}

#[test]
fn the_pipe_separator_preserves_a_cell_carriage_return() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[{
        "type":"table","columns":[{"type":"table_column"},{"type":"table_column"}],
        "children":[{"type":"table_body","children":[{"type":"table_row","children":[
            {"type":"table_cell","header":false,"children":[{"type":"cell_paragraph",
                "children":[{"type":"text","value":" a"},{"type":"text","value":"b\r"}]}]},
            {"type":"table_cell","header":false,"children":[{"type":"cell_paragraph",
                "children":[{"type":"code","value":"c"}]}]}
        ]}]}]}]}"#;
    let tree = decode_tree(wire, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert_eq!(result.source, "|  ab\r | `c` |\n");
    assert_eq!(result.diagnostics.len(), 1);
    assert_eq!(
        result.diagnostics.first().and_then(|d| d.path.as_deref()),
        Some("/children/0/children/0/children/0/children/0/children/0/children/0/value")
    );
    for extra in [
        r#",{"type":"soft_break"},{"type":"text","value":"z"}"#,
        r#",{"type":"text","value":"\nz"}"#,
    ] {
        let cell = wire.replace(r#""b\r"}"#, &format!(r#""b\r"}}{extra}"#));
        let tree = decode_tree(&cell, &TreeReadOptions::default())?;
        let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
        assert_eq!(result.source, "|  ab\r z | `c` |\n");
        assert_eq!(result.diagnostics.len(), 2);
        let paths: Vec<_> = result
            .diagnostics
            .iter()
            .filter_map(|d| d.path.as_deref())
            .collect();
        assert!(
            !paths.contains(
                &"/children/0/children/0/children/0/children/0/children/0/children/1/value"
            )
        );
    }
    Ok(())
}

#[test]
fn the_next_written_byte_decides_a_cr_loss() -> Result<(), Error> {
    for (following, expected, lost) in [
        (
            r#"{"type":"small_caps","children":[{"type":"text","value":""}]}"#,
            " ab\r\n",
            true,
        ),
        (
            r#"{"type":"small_caps","children":[{"type":"soft_break"},{"type":"text","value":"z"}]}"#,
            " ab\r\nz\n",
            true,
        ),
        (
            r#"{"type":"text","value":" ","attrs":{"classes":["x"]}}"#,
            " ab\r\n",
            true,
        ),
    ] {
        let wire = format!(
            r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":[{{"type":"text","value":" a"}},{{"type":"text","value":"b\r"}},{following}]}}]}}"#
        );
        let tree = decode_tree(&wire, &TreeReadOptions::default())?;
        let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
        assert_eq!(result.source, expected);
        let losses: Vec<_> = result
            .diagnostics
            .iter()
            .filter_map(|d| d.path.as_deref())
            .collect();
        assert_eq!(losses.contains(&"/children/0/children/1/value"), lost);
    }
    Ok(())
}

#[test]
fn a_new_run_after_code_is_still_on_the_same_line() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"code","value":"x"},{"type":"text","value":" "},{"type":"text","value":" b"},{"type":"text","value":"c\nd"}]}]}"#;
    let tree = decode_tree(wire, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert_eq!(result.source, "`x`  bc\nd\n");
    assert_eq!(result.diagnostics.len(), 1);
    assert_eq!(
        result.diagnostics.first().and_then(|d| d.path.as_deref()),
        Some("/children/0/children/3/value")
    );
    Ok(())
}

#[test]
fn the_end_of_a_transparent_wrapper_can_start_a_line() -> Result<(), Error> {
    for content in [
        r#"{"type":"text","value":"a"},{"type":"soft_break"}"#,
        r#"{"type":"text","value":""}"#,
    ] {
        let wire = format!(
            r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":[{{"type":"small_caps","children":[{content}]}},{{"type":"text","value":" "}},{{"type":"text","value":" b"}}]}}]}}"#
        );
        let tree = decode_tree(&wire, &TreeReadOptions::default())?;
        let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
        let paths: Vec<_> = result
            .diagnostics
            .iter()
            .filter_map(|d| d.path.as_deref())
            .collect();
        assert!(paths.contains(&"/children/0/children/1/value"), "{paths:?}");
        assert!(paths.contains(&"/children/0/children/2/value"), "{paths:?}");
    }
    Ok(())
}

#[test]
fn a_bare_hard_break_consumes_the_preceding_cr() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[{"type":"div","attrs":{"classes":["hardbreaks"]},"children":[{"type":"paragraph","children":[{"type":"text","value":" a"},{"type":"text","value":" b\r"},{"type":"hard_break"},{"type":"text","value":"z"}]}]}]}"#;
    let tree = decode_tree(wire, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert!(result.source.contains(" a b\r\nz"));
    let paths: Vec<_> = result
        .diagnostics
        .iter()
        .filter_map(|d| d.path.as_deref())
        .collect();
    assert!(
        paths.contains(&"/children/0/children/0/children/1/value"),
        "{paths:?}"
    );
    Ok(())
}

#[test]
fn blank_wrappers_keep_the_prefix_and_written_breaks_protect_cr() -> Result<(), Error> {
    let blank = r#"{"type":"small_caps","children":[{"type":"text","value":" "}]},{"type":"text","value":" "},{"type":"text","value":" b"}"#;
    let run = r#"{"type":"text","value":" a"},{"type":"text","value":"b\r"}"#;
    let language = format!(r#"{run},{{"type":"text","value":"","lang":"en"}}"#);
    let terminal = format!(r#"{run},{{"type":"hard_break"}}"#);
    for (nodes, index, lost) in [
        (blank, 2, true),
        (language.as_str(), 1, true),
        (terminal.as_str(), 1, false),
    ] {
        let wire = format!(
            r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"div","attrs":{{"classes":["hardbreaks"]}},"children":[{{"type":"paragraph","children":[{nodes}]}}]}}]}}"#
        );
        let tree = decode_tree(&wire, &TreeReadOptions::default())?;
        let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
        let path = format!("/children/0/children/0/children/{index}/value");
        let paths: Vec<_> = result
            .diagnostics
            .iter()
            .filter_map(|d| d.path.as_deref())
            .collect();
        assert_eq!(
            paths.contains(&path.as_str()),
            lost,
            "{paths:?} {:?}",
            result.source
        );
    }
    Ok(())
}

#[test]
fn line_end_losses_follow_trimming_and_the_recorded_opener() -> Result<(), Error> {
    let layout = carve::api::parse_with_layout(
        "::: hardbreaks\nabc\n:::\n",
        &carve::api::ParseOptions::default(),
    )?
    .layout;
    for (tail, recorded, lost) in [
        (
            r#"{"type":"small_caps","children":[{"type":"text","value":" "},{"type":"soft_break"},{"type":"text","value":"c"}]}"#,
            false,
            true,
        ),
        (
            r#"{"type":"hard_break"},{"type":"text","value":" "}"#,
            false,
            false,
        ),
        (
            r#"{"type":"hard_break"},{"type":"text","value":"z"}"#,
            true,
            false,
        ),
    ] {
        let wire = format!(
            r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"div","attrs":{{"classes":["hardbreaks"]}},"children":[{{"type":"paragraph","children":[{{"type":"text","value":" a"}},{{"type":"text","value":"b\r"}},{tail}]}}]}}]}}"#
        );
        let tree = decode_tree(&wire, &TreeReadOptions::default())?;
        let mut options = WriteOptions::default();
        options.layout = recorded.then(|| layout.clone());
        let result = Carve::new().write_with_diagnostics(&tree, &options)?;
        let paths: Vec<_> = result
            .diagnostics
            .iter()
            .filter_map(|d| d.path.as_deref())
            .collect();
        assert_eq!(
            paths.contains(&"/children/0/children/0/children/1/value"),
            lost,
            "{paths:?} {:?}",
            result.source
        );
    }
    Ok(())
}

#[test]
fn invisible_pairs_and_trimmed_nested_breaks_keep_their_loss_paths() -> Result<(), Error> {
    let run = r#"{"type":"text","value":" a"},{"type":"text","value":" b\r"}"#;
    let empty = format!(r#"{run},{{"type":"hard_break"}},{{"type":"text","value":""}}"#);
    let nested = format!(
        r#"{run},{{"type":"small_caps","children":[{{"type":"small_caps","children":[{{"type":"text","value":" "}},{{"type":"soft_break"}},{{"type":"text","value":"c"}}]}}]}}"#
    );
    let pair = r#"{"type":"strong","children":[]},{"type":"text","value":" "},{"type":"text","value":" b"}"#;
    for (nodes, index) in [(empty.as_str(), 1), (nested.as_str(), 1), (pair, 2)] {
        let wire = format!(
            r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"div","attrs":{{"classes":["hardbreaks"]}},"children":[{{"type":"paragraph","children":[{nodes}]}}]}}]}}"#
        );
        let tree = decode_tree(&wire, &TreeReadOptions::default())?;
        let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
        let paths: Vec<_> = result
            .diagnostics
            .iter()
            .filter_map(|d| d.path.as_deref())
            .collect();
        let path = format!("/children/0/children/0/children/{index}/value");
        assert!(
            paths.contains(&path.as_str()),
            "{paths:?} {:?}",
            result.source
        );
    }
    Ok(())
}

#[test]
fn the_normalized_sibling_list_decides_cr_adjacency() -> Result<(), Error> {
    for (tail, lost) in [
        (
            r#"{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"soft_break"},{"type":"text","value":"x"}],"annotation":[{"type":"text","value":"y"}]}]}"#,
            true,
        ),
        (
            r#"{"type":"hard_break"},{"type":"text","value":" "},{"type":"text","value":""}"#,
            false,
        ),
        (
            r#"{"type":"small_caps","children":[{"type":"text","value":" "},{"type":"text","value":""},{"type":"soft_break"},{"type":"text","value":"x"}]}"#,
            true,
        ),
        (
            r#"{"type":"text","value":" "},{"type":"strong","children":[]}"#,
            true,
        ),
        (
            r#"{"type":"text","value":" "},{"type":"strong","children":[]},{"type":"soft_break"},{"type":"text","value":"z"}"#,
            true,
        ),
    ] {
        let wire = format!(
            r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"div","attrs":{{"classes":["hardbreaks"]}},"children":[{{"type":"paragraph","children":[{{"type":"text","value":" a"}},{{"type":"text","value":"b\r"}},{tail}]}}]}}]}}"#
        );
        let tree = decode_tree(&wire, &TreeReadOptions::default())?;
        let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
        let paths: Vec<_> = result
            .diagnostics
            .iter()
            .filter_map(|d| d.path.as_deref())
            .collect();
        assert_eq!(result.source.contains("b\r\n"), lost, "{:?}", result.source);
        assert_eq!(
            paths.contains(&"/children/0/children/0/children/1/value"),
            lost,
            "{paths:?} {:?}",
            result.source
        );
    }
    Ok(())
}

#[test]
fn invisible_ruby_and_line_comments_preserve_changed_field_paths() -> Result<(), Error> {
    for nodes in [
        r#"{"type":"ruby","pairs":[]},{"type":"text","value":" "},{"type":"text","value":" a"},{"type":"text","value":" b\r"},{"type":"ruby","pairs":[]}"#,
        r#"{"type":"text","value":" a"},{"type":"text","value":" b "},{"type":"text","value":" "},{"type":"comment","form":"line","value":"note"}"#,
    ] {
        let wire = format!(
            r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":[{nodes}]}}]}}"#
        );
        let tree = decode_tree(&wire, &TreeReadOptions::default())?;
        let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
        assert_eq!(
            result
                .diagnostics
                .iter()
                .filter(|d| d.code == "field-unspellable")
                .count(),
            3,
            "{result:?}"
        );
    }
    Ok(())
}

#[test]
fn line_comment_consumes_blanks_across_invisible_siblings() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"text","value":" a"},{"type":"text","value":" b "},{"type":"ruby","pairs":[]},{"type":"small_caps","children":[]},{"type":"comment","form":"line","value":"note"}]}]}"#;
    let tree = decode_tree(wire, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    let paths: Vec<_> = result
        .diagnostics
        .iter()
        .filter_map(|d| d.path.as_deref())
        .collect();
    assert!(
        paths.contains(&"/children/0/children/1/value"),
        "{result:?}"
    );
    Ok(())
}

#[test]
fn comment_blanks_continue_through_nested_small_caps() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"text","value":" a"},{"type":"text","value":" b "},{"type":"small_caps","children":[{"type":"small_caps","children":[{"type":"text","value":" "}]}]},{"type":"comment","form":"line","value":"note"}]}]}"#;
    let tree = decode_tree(wire, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    let paths: Vec<_> = result
        .diagnostics
        .iter()
        .filter_map(|d| d.path.as_deref())
        .collect();
    assert!(
        paths.contains(&"/children/0/children/1/value"),
        "{result:?}"
    );
    Ok(())
}

#[test]
fn extension_fallback_and_lazy_comments_use_written_boundaries() -> Result<(), Error> {
    let extension = r#"{"type":"document","astVersion":"3.0","extensions":[{"name":"ex.empty","version":"1","required":false,"slots":[]}],"children":[{"type":"paragraph","children":[{"type":"text","value":" a"},{"type":"text","value":" b "},{"type":"inline_extension","name":"ex.empty","version":"1","children":[],"fallback":[]},{"type":"comment","form":"line","value":"note"}]}]}"#;
    let line = r#"{"type":"document","astVersion":"3.0","children":[{"type":"line_block","children":[{"type":"line","children":[{"type":"text","value":"a\r\nb"},{"type":"text","value":" c\r"},{"type":"comment","form":"line","value":"note"}]}]}]}"#;
    for (wire, field) in [
        (extension, "/children/0/children/1/value"),
        (line, "/children/0/children/0/children/1/value"),
    ] {
        let tree = decode_tree(wire, &TreeReadOptions::default())?;
        let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
        let paths: Vec<_> = result
            .diagnostics
            .iter()
            .filter_map(|d| d.path.as_deref())
            .collect();
        assert!(paths.contains(&field), "{result:?}");
    }
    Ok(())
}

fn check_boundary(
    wire: &str,
    options: &WriteOptions,
    expected: &str,
    parent: &str,
) -> Result<(), Error> {
    let tree = decode_tree(wire, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, options)?;
    assert_eq!(result.source, expected);
    let paths: Vec<_> = beside_the_list(&result.diagnostics)
        .into_iter()
        .filter(|entry| entry.code == "field-unspellable")
        .filter_map(|entry| entry.path.as_deref())
        // C2-W-117: a direction is lost beside the losses at the boundary.
        .filter(|path| !path.ends_with("/dir"))
        .collect();
    assert_eq!(
        paths,
        [format!("{parent}/0/value"), format!("{parent}/1/value")]
    );
    Ok(())
}

#[test]
fn a_lazy_comment_exposes_cr_after_the_final_text_trim() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"line_block","children":[{"type":"line","children":[
            {"type":"text","value":"a\r\nb"},{"type":"text","value":" c\r "},
            {"type":"comment","form":"line","value":"note"}
        ]}]}
    ]}"#;
    check_boundary(
        wire,
        &WriteOptions::default(),
        "::: |\na\r\nb c\r\n:::\n",
        "/children/0/children/0/children",
    )
}

#[test]
fn a_rejected_inline_source_leaves_the_comment_beside_the_text() -> Result<(), Error> {
    use carve::api::{StandardExtension, WriterExtension};
    let wire = r#"{"type":"document","astVersion":"3.0",
        "extensions":[{"name":"ex.empty","version":"1","required":false,"slots":[]}],
        "children":[{"type":"paragraph","children":[
            {"type":"text","value":" a"},{"type":"text","value":" b "},
            {"type":"inline_extension","name":"ex.empty","version":"1","children":[],
             "source":{"form":"inline","name":"empty","body":"x\n\ny"},"fallback":[]},
            {"type":"comment","form":"line","value":"note"}
        ]}]}"#;
    let options = WriteOptions::default()
        .with_writer_extensions([WriterExtension::Standard(StandardExtension::Tabs)]);
    check_boundary(wire, &options, " a b  %% note\n", "/children/0/children")
}

#[test]
fn an_attribute_suffix_does_not_hide_the_first_fallback_byte() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0",
        "extensions":[{"name":"ex.empty","version":"1","required":false,"slots":[]}],
        "children":[{"type":"paragraph","children":[
            {"type":"text","value":" a"},{"type":"text","value":" b\r"},
            {"type":"inline_extension","name":"ex.empty","version":"1","children":[],
             "fallback":[{"type":"soft_break"}],"attrs":{"classes":["x"]}}
        ]}]}"#;
    check_boundary(
        wire,
        &WriteOptions::default(),
        " a b\r\n",
        "/children/0/children",
    )
}

#[test]
fn a_block_comment_in_inline_content_uses_line_comment_spacing() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[
            {"type":"text","value":" a"},{"type":"text","value":" b "},
            {"type":"comment","form":"block","value":"note"}
        ]}
    ]}"#;
    check_boundary(
        wire,
        &WriteOptions::default(),
        " a b  %% note\n",
        "/children/0/children",
    )
}

#[test]
fn a_fallback_comment_consumes_blanks_before_the_attribute_suffix() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0",
        "extensions":[{"name":"ex.empty","version":"1","required":false,"slots":[]}],
        "children":[{"type":"paragraph","children":[
            {"type":"text","value":" a"},{"type":"text","value":" b "},
            {"type":"inline_extension","name":"ex.empty","version":"1","children":[],
             "fallback":[{"type":"comment","form":"line","value":"note"}],"attrs":{"classes":["x"]}}
        ]}]}"#;
    check_boundary(
        wire,
        &WriteOptions::default(),
        " a b %% note\n",
        "/children/0/children",
    )
}

#[test]
fn an_empty_citation_preserves_both_line_edges() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[
            {"type":"citation_group","raw":"","children":[]},
            {"type":"text","value":" "},{"type":"text","value":" b\r"},
            {"type":"citation_group","raw":"","children":[]}
        ]}
    ]}"#;
    let tree = decode_tree(wire, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert_eq!(result.source, "  b\r\n");
    let paths: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|entry| entry.code == "field-unspellable")
        .filter_map(|entry| entry.path.as_deref())
        .collect();
    assert_eq!(
        paths,
        [
            "/children/0/children/1/value",
            "/children/0/children/2/value"
        ]
    );
    Ok(())
}

#[test]
fn empty_raw_spellings_leave_a_carriage_return_next_to_lf() -> Result<(), Error> {
    for atom in [
        r#"{"type":"citation_group","raw":"","children":[]}"#,
        r#"{"type":"abbreviation","namespace":"abbr","key":""}"#,
    ] {
        let wire = format!(
            r#"{{"type":"document","astVersion":"3.0","children":[
            {{"type":"paragraph","children":[
                {{"type":"text","value":" a"}},{{"type":"text","value":" b\r"}},{atom}
            ]}}
        ]}}"#
        );
        check_boundary(
            &wire,
            &WriteOptions::default(),
            " a b\r\n",
            "/children/0/children",
        )?;
    }
    Ok(())
}

#[test]
fn the_final_trim_crosses_blank_siblings_without_a_written_suffix() -> Result<(), Error> {
    let blank = r#"{"type":"text","value":" ","dir":"rtl"}"#;
    let paragraph = |tail: &str| {
        format!(
            r#"{{"type":"document","astVersion":"3.0","children":[
            {{"type":"paragraph","children":[
                {{"type":"text","value":" a"}},{{"type":"text","value":" b\r"}},{tail}
            ]}}
        ]}}"#
        )
    };
    // A space from a wrapper is dropped the same way.
    let nested = r#"{"type":"small_caps","children":[{"type":"text","value":" "}]}"#;
    let tails = [
        blank.to_string(),
        format!("{blank},{blank}"),
        format!("{nested},{blank}"),
    ];
    for tail in tails {
        check_boundary(
            &paragraph(&tail),
            &WriteOptions::default(),
            " a b\r\n",
            "/children/0/children",
        )?;
    }
    Ok(())
}

#[test]
fn a_ruby_base_comment_consumes_the_preceding_blank() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[
            {"type":"text","value":" a"},{"type":"text","value":" b "},
            {"type":"ruby","pairs":[{"type":"ruby_pair",
              "base":[{"type":"comment","form":"line","value":"note"}],
              "annotation":[{"type":"text","value":"x"}]}]}
        ]}
    ]}"#;
    check_boundary(
        wire,
        &WriteOptions::default(),
        " a b %% note(x)\n",
        "/children/0/children",
    )
}

#[test]
fn the_text_directly_before_a_soft_break_has_its_own_trim() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[
            {"type":"text","value":" a"},{"type":"text","value":" b\r"},
            {"type":"text","value":" ","dir":"rtl"},
            {"type":"soft_break"},{"type":"text","value":"x"}
        ]}
    ]}"#;
    let tree = decode_tree(wire, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert_eq!(result.source, " a b\r\nx\n");
    let paths: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|entry| entry.code == "field-unspellable")
        .filter_map(|entry| entry.path.as_deref())
        .collect();
    assert_eq!(
        paths,
        [
            "/children/0/children/0/value",
            "/children/0/children/1/value",
            "/children/0/children/2/dir"
        ]
    );
    Ok(())
}

#[test]
fn a_local_trim_inside_small_caps_exposes_the_first_break() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[
            {"type":"text","value":" a"},{"type":"text","value":" b\r"},
            {"type":"small_caps","children":[
                {"type":"text","value":" ","dir":"rtl"},
                {"type":"soft_break"},{"type":"text","value":"x"}
            ]}
        ]}
    ]}"#;
    check_boundary(
        wire,
        &WriteOptions::default(),
        " a b\r\nx\n",
        "/children/0/children",
    )
}

#[test]
fn a_verbatim_comment_opener_consumes_the_joined_blank() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[
            {"type":"text","value":" a"},{"type":"text","value":" b "},
            {"type":"citation_group","raw":"%% hi","children":[]}
        ]}
    ]}"#;
    check_boundary(
        wire,
        &WriteOptions::default(),
        " a b %% hi\n",
        "/children/0/children",
    )
}

#[test]
fn the_selected_fallback_survives_narrowing_to_a_child_loss() -> Result<(), Error> {
    use carve::api::{StandardExtension, WriterExtension};
    let wire = r#"{"type":"document","astVersion":"3.0",
        "extensions":[{"name":"ex.empty","version":"1","required":false,"slots":[]}],
        "children":[{"type":"paragraph","children":[
            {"type":"text","value":" a"},{"type":"text","value":" b\r"},
            {"type":"inline_extension","name":"ex.empty","version":"1","children":[],
             "source":{"form":"inline","name":"empty","body":"x\n\ny"},
             "fallback":[{"type":"small_caps","children":[
                 {"type":"soft_break"},{"type":"text","value":"x"}
             ]}]}
        ]}]}"#;
    let options = WriteOptions::default()
        .with_writer_extensions([WriterExtension::Standard(StandardExtension::Tabs)]);
    check_boundary(wire, &options, " a b\r\nx\n", "/children/0/children")
}

#[test]
fn an_escaped_opener_in_a_ruby_base_keeps_the_joined_blank() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[
            {"type":"text","value":" a"},{"type":"text","value":" b "},
            {"type":"ruby","pairs":[{"type":"ruby_pair",
              "base":[{"type":"text","value":"%% hi"}],
              "annotation":[{"type":"text","value":"y"}]}]}
        ]}
    ]}"#;
    let tree = decode_tree(wire, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert_eq!(result.source, " a b \\%% hi(y)\n");
    let paths: Vec<_> = result
        .diagnostics
        .iter()
        .filter_map(|entry| entry.path.as_deref())
        .collect();
    assert_eq!(
        paths,
        ["/children/0/children/0/value", "/children/0/children/2"]
    );
    Ok(())
}

#[test]
fn a_comment_with_a_line_ending_takes_the_joined_texts() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[
            {"type":"text","value":"A"},{"type":"comment","form":"line","value":"hi\n"},
            {"type":"text","value":" "},{"type":"text","value":" "},{"type":"text","value":" b"}
        ]}
    ]}"#;
    let tree = decode_tree(wire, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert_eq!(result.source, "A %% hi    b\n");
    let paths: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|entry| entry.code == "field-unspellable")
        .filter_map(|entry| entry.path.as_deref())
        .collect();
    assert_eq!(
        paths,
        [
            "/children/0/children/1/value",
            "/children/0/children/2/value",
            "/children/0/children/3/value",
            "/children/0/children/4/value",
        ]
    );
    Ok(())
}

#[test]
fn an_escaped_opener_preserves_the_blank_after_repair() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[
            {"type":"text","value":" a"},{"type":"text","value":" b "},
            {"type":"text","value":"%% hi","dir":"rtl"}
        ]}
    ]}"#;
    let tree = decode_tree(wire, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert_eq!(result.source, " a b \\%% hi\n");
    let paths: Vec<_> = result
        .diagnostics
        .iter()
        .filter_map(|entry| entry.path.as_deref())
        .collect();
    assert_eq!(
        paths,
        ["/children/0/children/0/value", "/children/0/children/2/dir"]
    );
    Ok(())
}
