//! 0.1 export assertions ported to the 0.2 tree and public export API.

use crate::cli_stdin::WriteStdin;
use carve::api::{self, Carve, ParseOptions, RenderOptions, WriteOptions};
use carve::export::{self, ExportOptions};
use carve::include::{Cause, Includes, Request};
use std::fmt::Write as _;
use std::process::{Command, Stdio};
use std::sync::Arc;

fn md(source: &str) -> String {
    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    export::to_markdown(&tree, &ExportOptions::default())
        .unwrap()
        .output
}

#[test]
fn code_payload_keeps_all_blank_lines_7104() {
    // Port of carve-js 0.1.17 test/a-multi-blank-code-payload-reaches-the-markdown-target.test.ts.
    for blanks in 0..=4 {
        let source = format!("```\nx\n{}y\n```\n", "\n".repeat(blanks));
        assert_eq!(md(&source), source, "{blanks} blank payload lines");
        let before = format!("```\n{}x\n```\n", "\n".repeat(blanks));
        assert_eq!(md(&before), before, "{blanks} leading blank payload lines");
        let after = format!("```\nx\n{}```\n", "\n".repeat(blanks));
        assert_eq!(md(&after), after, "{blanks} trailing blank payload lines");
    }
}

#[test]
fn code_payload_fence_lookalikes_do_not_end_the_fence_7104() {
    for payload in ["---```", "- ```", "> ```"] {
        let source = format!("```\na\n{payload}\n\n\nb\n```\n");
        assert_eq!(md(&source), source, "payload {payload}");
    }
}

#[test]
fn tab_indented_backticks_stay_in_code_payload_7104() {
    let tree = api::decode_tree(
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"code_block","value":"a\n\t```\n\n\n\nb\n"}]}"#,
&api::TreeReadOptions::default(),
    )
    .unwrap();
    let output = export::to_markdown(&tree, &ExportOptions::default())
        .unwrap()
        .output;
    assert!(output.contains("\t```\n\n\n\nb\n"), "{output:?}");
}

#[test]
fn unused_footnote_heading_does_not_shift_slug_7110() {
    // Port of carve-php 0.1.18 tests/MarkdownExportCommonMarkSweepTest.php.
    assert_eq!(
        md("</#H>\n\n[^n]: # H\n\n[^m]: # H\n\ny[^m]\n"),
        "[H](#h)\n\ny[^m]\n\n[^n]: # H\n[^m]: # H\n"
    );
    assert!(
        md("</#H>\n\n[^n]: [^u]\n\n[^u]: # H\n\n[^m]: # H\n\ny[^m]\n").starts_with("[H](#h)\n")
    );
    assert!(md("</#H>\n\n[^m]: # H\n\n[^m]: # H\n\ny[^m]\n").starts_with("[H](#h)\n"));
}

#[test]
fn unused_included_footnote_does_not_reach_other_definitions_7110() {
    let resolver = Arc::new(|request: &Request<'_>| {
        ((request.path == "notes.crv")
            .then(|| {
                (
                    b"[^unused]: [^ghost]\n\n[^ghost]: # H\n".to_vec(),
                    "notes.crv".to_string(),
                )
            })
            .ok_or(Cause::NotFound))
        .map(|(text, id)| carve::api::IncludeAnswer::new(text, id))
    });
    let opts = {
        let mut value = RenderOptions::default();
        value.includes = Some(Includes::new(resolver));
        value
    };
    let tree = api::parse("{{ notes.crv }}\n\n</#H>\n\n# H\n", &opts.parse_options()).unwrap();
    let output = export::to_markdown(&tree, &ExportOptions::default())
        .unwrap()
        .output;
    assert!(output.contains("[H](#h)"), "{output}");
}

#[test]
fn unresolved_xref_bracket_in_link_label_7035() {
    // Port of carve-js 0.1.17 test/issue-3695-3696-markdown-label-brackets.test.ts.
    assert_eq!(md("[a </#x]> b](u)\n"), "[a </#x\\]> b](u)\n");
}

#[test]
fn lone_underscores_are_bare_7072() {
    // Port of carve-rs 0.1.14 tests/markdown_underscore_escapes.rs.
    assert_eq!(md("trailing_\n"), "trailing_\n");
    assert_eq!(md("_leading\n"), "_leading\n");
    assert_eq!(md("the _ mark\n"), "the _ mark\n");
    assert_eq!(md("_paired_\n"), "\\_paired\\_\n");
}

#[test]
fn adjacent_text_nodes_do_not_pair_bare_underscores_7072() {
    let tree = api::decode_tree(
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"text","value":"a _"},{"type":"text","value":"b_"}]}]}"#,
&api::TreeReadOptions::default(),
    )
    .unwrap();
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .unwrap()
            .output,
        "a \\_b\\_\n"
    );
}

#[test]
fn literal_underscores_do_not_pair_across_a_deletion_7072() {
    assert_eq!(md("\\_a{-b-}c\\_\n"), "\\_a~~b~~c\\_\n");
}

#[test]
fn literal_underscores_do_not_pair_through_a_span_7072() {
    let tree = api::decode_tree(
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"text","value":"_a"},{"type":"span","children":[{"type":"text","value":"b_"}]}]}]}"#,
&api::TreeReadOptions::default(),
    )
    .unwrap();
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .unwrap()
            .output,
        "\\_ab\\_\n"
    );
}

#[test]
fn deletion_uses_gfm_strike_7097() {
    // Port of carve-rs 0.1.14 tests/a_markdown_deletion_is_not_a_strike.rs.
    assert_eq!(md("delete {-del-} here\n"), "delete ~~del~~ here\n");
}

#[test]
fn deletion_keeps_its_element_where_tildes_cannot_pair_7097() {
    // Matches carve-js main (d46e504): runs that cannot flank or that touch another tilde run.
    assert_eq!(
        md("a{-!b-}c\n"),
        "a<del class=\"critic-delete\">!b</del>c\n"
    );
    assert_eq!(
        md("x{-b!-}y\n"),
        "x<del class=\"critic-delete\">b!</del>y\n"
    );
    assert_eq!(
        md("{-a-}{-b-}\n"),
        "<del class=\"critic-delete\">a</del><del class=\"critic-delete\">b</del>\n"
    );
}

#[test]
fn tilde_fence_separates_a_tilde_language_7112() {
    // Port of carve-js 0.1.17 test/markdown-fence-info-backticks.test.ts.
    let tree = api::decode_tree(
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"code_block","syntax":"~x","title":[{"type":"text","value":"a`b"}],"value":"body\n"},{"type":"paragraph","children":[{"type":"text","value":"after"}]}]}"#,
&api::TreeReadOptions::default(),
    )
    .unwrap();
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .unwrap()
            .output,
        "~~~ ~x \"a`b\"\nbody\n~~~\n\nafter\n"
    );
}

#[test]
fn line_block_indentation_7046() {
    // Port of carve-js 0.1.17 test/non-breaking-space.test.ts.
    assert_eq!(
        md("::: |\nflush\n  indented\n:::\n"),
        "flush\\\n\u{a0}\u{a0}indented\n"
    );
}

#[test]
fn terminal_hard_break_inside_strong_7050() {
    // Port of carve-php 0.1.18 tests/TestCase/Renderer/MarkdownWrapperHardBreakTest.php.
    assert_eq!(md("{*a \\\n*}\n"), "**a <br>**\n");
    assert_eq!(md("seed\\\n"), "seed<br>\n");
}

#[test]
fn unresolved_footnote_keeps_visible_attributes_7037() {
    // Port of carve-js 0.1.17 test/unresolved-footnote-keeps-attribute-run.test.ts.
    let tree = api::parse("x[^n]{.c}\n", &ParseOptions::default()).unwrap();
    assert_eq!(
        export::to_plain_text(&tree, &export::PlainTextExportOptions::default())
            .unwrap()
            .output,
        "x[^n]{.c}\n"
    );
    assert_eq!(
        export::to_ansi(&tree, &export::AnsiExportOptions::default())
            .unwrap()
            .output,
        "x[^n]{.c}\n"
    );
}

#[test]
fn promoted_image_reports_dropped_block_attributes_5021() {
    // Port of carve-rs 0.1.14 tests/a_promoted_image_reports_its_block_attribute_run.rs.
    let tree = api::parse(
        "{.outer k=one}\n![a](b){.inner k=two}\n",
        &ParseOptions::default(),
    )
    .unwrap();
    let written = export::to_markdown(&tree, &ExportOptions::default()).unwrap();
    assert_eq!(written.output, "![a](b)\n");
    assert_eq!(written.diagnostics.len(), 1);
    assert_eq!(written.diagnostics[0].code, "markdown-attributes-dropped");
    assert_eq!(written.diagnostics[0].path.as_deref(), Some("/children/0"));
}

#[test]
fn cli_reports_the_export_target_losses_5021() {
    let report = std::env::temp_dir().join(format!("carve-5021-{}.json", std::process::id()));
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["render", "--to", "markdown", "--report-losses"])
        .arg(&report)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all_or_broken_pipe(b"{.outer k=one}\n![a](b){.inner k=two}\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success());
    assert_eq!(result.stdout, b"![a](b)\n");
    let body: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(report).unwrap()).unwrap();
    assert_eq!(
        body["files"][0]["diagnostics"][0]["code"],
        "markdown-attributes-dropped"
    );
}

#[test]
fn cli_caps_selected_export_losses_5021() {
    let report = std::env::temp_dir().join(format!("carve-5021-cap-{}.json", std::process::id()));
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args([
            "render",
            "--to",
            "markdown",
            "--max-render-losses",
            "0",
            "--report-losses",
        ])
        .arg(&report)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all_or_broken_pipe(b"{.outer k=one}\n![a](b){.inner k=two}\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success());
    assert_eq!(result.stdout, b"![a](b)\n");
    let body: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(report).unwrap()).unwrap();
    assert_eq!(body["files"][0]["diagnostics"], serde_json::json!([]));
    assert_eq!(body["files"][0]["suppressed"], 1);
}

#[test]
fn cli_allows_selected_export_loss_5021() {
    let report = std::env::temp_dir().join(format!("carve-5021-allow-{}.json", std::process::id()));
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args([
            "render",
            "--to",
            "markdown",
            "--allow-loss",
            "markdown-attributes-dropped",
            "--strict-losses",
            "--report-losses",
        ])
        .arg(&report)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all_or_broken_pipe(b"{.outer k=one}\n![a](b){.inner k=two}\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success());
    assert_eq!(result.stdout, b"![a](b)\n");
    let body: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(report).unwrap()).unwrap();
    assert_eq!(body["files"][0]["diagnostics"], serde_json::json!([]));
    assert_eq!(body["files"][0]["suppressed"], 0);
}

#[test]
fn cli_strict_export_keeps_source_diagnostics_5021() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["render", "--strict", "--to", "markdown", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all_or_broken_pipe(b"```\nx\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert_eq!(result.status.code(), Some(1));
}

#[test]
fn cli_export_reports_source_losses_5021() {
    let report =
        std::env::temp_dir().join(format!("carve-5021-source-{}.json", std::process::id()));
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args([
            "render",
            "--to",
            "markdown",
            "--strict-losses",
            "--report-losses",
        ])
        .arg(&report)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all_or_broken_pipe(b"`x`{=latex}\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert_eq!(result.status.code(), Some(1));
    assert!(result.stdout.is_empty());
    let body: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(report).unwrap()).unwrap();
    assert_eq!(
        body["files"][0]["diagnostics"][0]["code"],
        "raw-format-dropped"
    );
}

#[test]
fn cli_loss_report_counts_capped_include_causes_5021() {
    let input =
        std::env::temp_dir().join(format!("carve-5021-includes-{}.crv", std::process::id()));
    let report =
        std::env::temp_dir().join(format!("carve-5021-includes-{}.json", std::process::id()));
    let mut source = String::new();
    for i in 0..105 {
        let _ = writeln!(source, "{{{{ missing{i}.crv }}}}\n");
    }
    std::fs::write(&input, source).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args([
            "render",
            "--to",
            "markdown",
            "--max-render-losses",
            "1000",
            "--report-losses",
        ])
        .arg(&report)
        .arg(&input)
        .output()
        .unwrap();
    assert!(result.status.success());
    let body: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(report).unwrap()).unwrap();
    assert!(body["files"][0]["suppressed"].as_u64().unwrap() > 0);
}

#[test]
fn unspellable_inline_drops_its_attributes_7083() {
    // Port of carve-grammars v0.1.24 tests/interchange-nodes-test.js.
    let source = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"small_caps","attrs":{"id":"agency","classes":["org"]},"children":[{"type":"text","value":"nasa"}]}]}]}"#;
    let tree = api::decode_tree(source, &api::TreeReadOptions::default()).unwrap();
    let written = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    assert_eq!(written.source, "nasa\n");
    assert_eq!(written.diagnostics.len(), 1);
    assert_eq!(written.diagnostics[0].code, "structure-unspellable");
}

#[test]
fn nested_unspellable_inline_and_ruby_drop_only_their_own_attributes_7083() {
    // Additional shapes from carve-grammars v0.1.24 tests/interchange-nodes-test.js.
    let nested = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"span","attrs":{"id":"outer"},"children":[{"type":"small_caps","attrs":{"id":"inner"},"children":[{"type":"text","value":"word"}]}]}]}]}"#;
    let tree = api::decode_tree(nested, &api::TreeReadOptions::default()).unwrap();
    assert_eq!(
        Carve::new()
            .write_with_diagnostics(&tree, &WriteOptions::default())
            .unwrap()
            .source,
        "[word]{#outer}\n"
    );

    let ruby = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"ruby","attrs":{"classes":["furigana"]},"pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"a"}],"annotation":[{"type":"text","value":"b"}]}]}]}]}"#;
    let tree = api::decode_tree(ruby, &api::TreeReadOptions::default()).unwrap();
    assert_eq!(
        Carve::new()
            .write_with_diagnostics(&tree, &WriteOptions::default())
            .unwrap()
            .source,
        "a(b)\n"
    );
}

#[test]
fn nested_heading_needs_no_blank_before_it_7074() {
    // Port of carve-rs 0.1.14 tests/markdown_blank_below_a_nested_list_before_an_image.rs.
    assert_eq!(md("- - text\n\n  # h\n\n- c\n"), "- - text\n  # h\n\n- c\n");
}

#[test]
fn link_definition_language_reaches_the_link_7036() {
    // Port of carve-php 0.1.18 tests/TestCase/Renderer/StructuralAttributeOrderTest.php.
    assert_eq!(
        api::render("[a][r]\n\n[r]: /u {:x}\n", &RenderOptions::default()).unwrap(),
        "<p><a href=\"/u\" lang=\"x\">a</a></p>"
    );
}

#[test]
fn expanded_include_caption_is_written_once_7069() {
    // Port of carve-php 0.1.18 tests/TestCase/Transform/TableIncludeSelectionTest.php.
    let resolver = Arc::new(|request: &Request<'_>| {
        ((request.path == "data.csv")
            .then(|| (b"Name,Price\nA,1\n".to_vec(), "data.csv".to_string()))
            .ok_or(Cause::NotFound))
        .map(|(text, id)| carve::api::IncludeAnswer::new(text, id))
    });
    let opts = {
        let mut value = RenderOptions::default();
        value.includes = Some(Includes::new(resolver));
        value
    };
    let tree = api::parse(
        "{table}\n{{ data.csv @code:csv @rows:2-2 }}\n^ Plans\n",
        &opts.parse_options(),
    )
    .unwrap();
    let md = export::to_markdown(&tree, &ExportOptions::default())
        .unwrap()
        .output;
    let plain = export::to_plain_text(&tree, &ExportOptions::default())
        .unwrap()
        .output;
    assert_eq!(md, "| Name | Price |\n| --- | --- |\n| A | 1 |\n\nPlans\n");
    assert_eq!(plain, "Name | Price\nA | 1\nPlans\n");
}

#[test]
fn generated_variants_of_changed_export_families() {
    // One thousand deterministic changes of content, blank depth, indentation, and labels.
    let resolver = Arc::new(|request: &Request<'_>| {
        ((request.path == "data.csv")
            .then(|| (b"Name,Price\nA,1\n".to_vec(), "data.csv".to_string()))
            .ok_or(Cause::NotFound))
        .map(|(text, id)| carve::api::IncludeAnswer::new(text, id))
    });
    let include_opts = {
        let mut value = RenderOptions::default();
        value.includes = Some(Includes::new(resolver));
        value
    };
    for i in 0..1000 {
        let word = format!("item{i}");
        check_text_variants(i, &word);
        check_code_container_variants(i, &word);
        check_structure_variants(i, &word, &include_opts);
    }
}

fn check_text_variants(i: usize, word: &str) {
    let blanks = "\n".repeat(i % 5 + 1);
    let code = format!("```\n{word}\n{blanks}end\n```\n");
    assert_eq!(md(&code), code, "code payload {i}");

    let lookalike = ["---```", "- ```", "> ```"][i % 3];
    let code = format!("```\n{word}\n{lookalike}\n{blanks}end\n```\n");
    assert_eq!(md(&code), code, "code fence lookalike {i}");

    let tree = api::decode_tree(&format!(
        r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"code_block","value":"{word}\n\t```\n\n\n\nend\n"}}]}}"#
    ), &api::TreeReadOptions::default())
    .unwrap();
    let output = export::to_markdown(&tree, &ExportOptions::default())
        .unwrap()
        .output;
    assert!(
        output.contains("\t```\n\n\n\nend\n"),
        "tab fence {i}: {output:?}"
    );

    let source = format!("delete {{-{word}-}} here\n");
    assert_eq!(
        md(&source),
        format!("delete ~~{word}~~ here\n"),
        "delete {i}"
    );

    let source = if i % 2 == 0 {
        format!("{word}_\n")
    } else {
        format!("the _ {word}\n")
    };
    assert_eq!(md(&source), source, "lone underscore {i}");

    let source = format!(
        r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":[{{"type":"text","value":"{word} _"}},{{"type":"text","value":"b_"}}]}}]}}"#
    );
    let tree = api::decode_tree(&source, &api::TreeReadOptions::default()).unwrap();
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .unwrap()
            .output,
        format!("{word} \\_b\\_\n"),
        "split underscores {i}"
    );

    let source = format!("\\_{word}{{-b-}}c\\_\n");
    assert_eq!(
        md(&source),
        format!("\\_{word}~~b~~c\\_\n"),
        "sibling underscores {i}"
    );

    let source = format!("[{word} </#x]> b](u)\n");
    assert_eq!(
        md(&source),
        format!("[{word} </#x\\]> b](u)\n"),
        "link label {i}"
    );

    let indent = " ".repeat(i % 5 + 1);
    let source = format!("::: |\nflush\n{indent}{word}\n:::\n");
    assert_eq!(
        md(&source),
        format!("flush\\\n{}{word}\n", "\u{a0}".repeat(i % 5 + 1)),
        "line indent {i}"
    );

    let source = format!("{{*{word} \\\n*}}\n");
    assert_eq!(md(&source), format!("**{word} <br>**\n"), "hard break {i}");
}

fn check_code_container_variants(i: usize, word: &str) {
    let blanks = i % 4 + 1;
    if i % 2 == 0 {
        let source = format!(
            "- item\n\n  ```\n  {word}\n{}  end\n  ```\n",
            "  \n".repeat(blanks)
        );
        let expected = format!(
            "- item\n  ```\n  {word}\n{}  end\n  ```\n",
            "\n".repeat(blanks)
        );
        assert_eq!(md(&source), expected, "list code payload {i}");
    } else {
        let source = format!("> ```\n> {word}\n{}> end\n> ```\n", "> \n".repeat(blanks));
        let expected = format!("> ```\n> {word}\n{}> end\n> ```\n", ">\n".repeat(blanks));
        assert_eq!(md(&source), expected, "quote code payload {i}");
    }
}

fn check_structure_variants(i: usize, word: &str, include_opts: &RenderOptions) {
    let source = format!("[{word}]{{.{word}}}\n");
    let tree = api::parse(&source, &ParseOptions::default()).unwrap();
    let result = export::to_markdown(&tree, &ExportOptions::default()).unwrap();
    assert_eq!(result.output, format!("{word}\n"), "span text {i}");
    assert!(result.diagnostics.is_empty(), "span attributes {i}");

    let source = format!("</#H>\n\n[^u{i}]: # H\n\n[^m]: # H\n\n{word}[^m]\n");
    assert!(md(&source).starts_with("[H](#h)\n"), "unused footnote {i}");

    let source = format!("[{word}][r]\n\n[r]: /u {{:{word}}}\n");
    assert_eq!(
        api::render(&source, &RenderOptions::default()).unwrap(),
        format!("<p><a href=\"/u\" lang=\"{word}\">{word}</a></p>"),
        "definition language {i}"
    );

    let source = format!("x[^n]{{.{word}}}\n");
    let tree = api::parse(&source, &ParseOptions::default()).unwrap();
    assert_eq!(
        export::to_plain_text(&tree, &ExportOptions::default())
            .unwrap()
            .output,
        source,
        "visible note attributes {i}"
    );

    let source = format!("- - {word}\n\n  # title{i}\n\n- next\n");
    assert_eq!(
        md(&source),
        format!("- - {word}\n  # title{i}\n\n- next\n"),
        "nested heading {i}"
    );

    let source = format!(
        r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"code_block","syntax":"~{word}","title":[{{"type":"text","value":"a`b"}}],"value":"body\n"}}]}}"#
    );
    let tree = api::decode_tree(&source, &api::TreeReadOptions::default()).unwrap();
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .unwrap()
            .output,
        format!("~~~ ~{word} \"a`b\"\nbody\n~~~\n"),
        "tilde fence {i}"
    );

    let source = format!(
        r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":[{{"type":"small_caps","attrs":{{"id":"{word}"}},"children":[{{"type":"text","value":"nasa"}}]}}]}}]}}"#
    );
    let tree = api::decode_tree(&source, &api::TreeReadOptions::default()).unwrap();
    assert_eq!(
        Carve::new()
            .write_with_diagnostics(&tree, &WriteOptions::default())
            .unwrap()
            .source,
        "nasa\n",
        "unspellable inline attributes {i}"
    );

    let source = format!("{{table}}\n{{{{ data.csv @code:csv @rows:2-2 }}}}\n^ Plan{i}\n");
    let tree = api::parse(&source, &include_opts.parse_options()).unwrap();
    for output in [
        export::to_markdown(&tree, &ExportOptions::default())
            .unwrap()
            .output,
        export::to_plain_text(&tree, &ExportOptions::default())
            .unwrap()
            .output,
    ] {
        assert_eq!(
            output.matches(&format!("Plan{i}")).count(),
            1,
            "caption {i}"
        );
    }
}
