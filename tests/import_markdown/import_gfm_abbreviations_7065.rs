//! 0.1 GFM abbreviation import port for carve#7065.
//! The abbreviation assertion comes from the 0.1.18
//! `MarkdownImportFixedPointTest::testImportUsesWriterSpellings`.

use crate::cli_stdin::WriteStdin;
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn gfm(source: &str) -> String {
    let imported = Carve::new()
        .import_from(
            source,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("GFM import");
    assert!(
        imported
            .diagnostics
            .iter()
            .all(|entry| entry.channel != "render-loss"),
        "{source:?}: {:?}",
        imported.diagnostics
    );
    imported.source
}

#[test]
fn gfm_abbreviation_definitions_and_elements() {
    assert_eq!(
        gfm("*[HTML]: Hyper Text Markup Language\n\n<abbr title=\"Custom\">HTML</abbr>\n"),
        "*[HTML]: Hyper Text Markup Language\n\n[HTML]{abbr=Custom}\n"
    );
    assert_eq!(
        gfm("*[A]: a\n\n*[A]: b\n\n<abbr title=\"b\">A</abbr> here.\n"),
        "*[A]: a\n\n*[A]: b\n\n[A]{abbr=b} here.\n"
    );
}

#[test]
fn unmatched_abbreviation_close_stays_raw_html() {
    assert_eq!(
        gfm("hello </abbr> world\n"),
        "hello `</abbr>`{=html} world\n"
    );
}

#[test]
fn whitespace_before_abbreviation_close_is_a_matched_tag() {
    assert_eq!(gfm("<abbr title=\"x\">A</abbr >\n"), "[A]{abbr=x}\n");
}

#[test]
fn definition_immediately_before_text_keeps_both_lines() {
    assert_eq!(gfm("*[A]: Apple\ntext\n"), "*[A]: Apple\n\ntext\n");
}

#[test]
fn definition_followed_by_multiline_inline_keeps_the_suffix() {
    for (input, suffix) in [
        ("*[A]: **foo\nbar**\n", "bar"),
        ("*[A]: [foo\nbar](x)\n", "bar"),
        ("*[A]: `foo\nbar`\n", "bar"),
    ] {
        let source = gfm(input);
        assert!(source.contains(suffix), "{input:?}: {source}");
    }
}

#[test]
fn multiline_code_span_keeps_its_definition_and_following_text() {
    assert_eq!(gfm("*[A]: `foo\nbar`\n"), "*[A]: `foo bar`\n");
    let source = gfm("*[A]: `foo\nbar`\nbaz\n");
    assert!(source.contains("*[A]: `foo bar`"), "{source}");
    assert!(source.contains("baz"), "{source}");
}

#[test]
fn image_is_a_boundary_for_adjacent_abbreviations() {
    assert_eq!(
        gfm("*[A]: Apple\n\nA![x](u)A\n"),
        "*[A]: Apple\n\nA![x](u)A\n"
    );
}

#[test]
fn trailing_nonbreaking_space_of_an_expansion_is_trimmed_as_in_carve_js() {
    assert_eq!(gfm("*[A]: word\u{a0}\n"), "*[A]: word\n");
}

#[test]
fn cli_import_accepts_abbreviation_definitions_and_uses() {
    use std::process::{Command, Stdio};

    let mut process = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["import", "--from", "gfm", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run carve");
    process
        .stdin
        .take()
        .unwrap()
        .write_all_or_broken_pipe(b"*[A]: a\n\n<abbr title=\"b\">A</abbr> here.\n")
        .unwrap();
    let output = process.wait_with_output().expect("CLI output");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "*[A]: a\n\n[A]{abbr=b} here.\n"
    );
}

#[test]
fn word_boundaries_across_semantic_spans_follow_the_carve_parser() {
    assert_eq!(
        gfm("*[A]: a\n\npre<abbr title=\"b\">A</abbr>post\n"),
        "*[A]: a\n\npre[A]{abbr=b}post\n"
    );
    assert_eq!(gfm("*[A]: a\n\nA here.\n"), "*[A]: a\n\nA here.\n");
    assert_eq!(
        gfm("*[A]: a\n\npre<abbr title=\"a\">A</abbr>post\n"),
        "*[A]: a\n\npre[A]{abbr=a}post\n"
    );
    assert_eq!(gfm("*[A]: a\n\nA`x`\n"), "*[A]: a\n\nA`x`\n");
}

#[test]
fn word_boundaries_inside_a_gfm_table_cell_are_kept() {
    let source = gfm("*[A]: Apple\n\n| x |\n|---|\n| pre**A**post |\n");
    assert!(source.contains("|="), "{source}");
    assert!(source.contains("pre"), "{source}");
    assert!(source.contains("post"), "{source}");
}

#[test]
fn five_hundred_abbreviation_variants_keep_definitions_and_semantic_spans() {
    for index in 0..500 {
        let key = format!("K{index}");
        let expansion = format!("Meaning {index}");
        let authored = format!("Custom {index}");
        let input =
            format!("*[{key}]: {expansion}\n\n<abbr title=\"{authored}\">{key}</abbr> here.\n");
        let expected = format!("*[{key}]: {expansion}\n\n[{key}]{{abbr=\"{authored}\"}} here.\n");
        assert_eq!(gfm(&input), expected, "variant {index}");
    }
}

#[test]
fn five_hundred_sibling_and_container_variants_keep_abbreviations() {
    let before = [
        "Before.\n\n",
        "> Before.\n\n",
        "> > Before.\n\n",
        "- Before.\n\n",
        "- Before.\n  - Nested.\n\n",
    ];
    let after = [
        "After.\n",
        "> After.\n",
        "> > After.\n",
        "- After.\n",
        "- After.\n  - Nested.\n",
    ];
    for index in 0..500 {
        let key = format!("K{index}");
        let definition = format!("*[{key}]: Meaning {index}");
        let semantic = format!("[{key}]{{abbr=\"Custom {index}\"}} here.");
        let input = format!(
            "{}{definition}\n\n<abbr title=\"Custom {index}\">{key}</abbr> here.\n\n{}",
            before[index % before.len()],
            after[(index / before.len()) % after.len()]
        );
        let source = gfm(&input);
        assert!(source.contains(&definition), "variant {index}: {source}");
        assert!(source.contains(&semantic), "variant {index}: {source}");
    }
}

#[test]
fn five_hundred_opaque_boundary_and_wrapped_definition_variants() {
    for index in 0..500 {
        let key = format!("K{index}");
        let input = if index % 2 == 0 {
            format!("*[{key}]: `foo{index}\nbar{index}`\n\n{key}\n")
        } else {
            format!("*[{key}]: Apple{index}\n\n{key}![x](u){key}\n")
        };
        let source = gfm(&input);
        assert!(
            source.starts_with(&format!("*[{key}]: ")),
            "variant {index}: {source}"
        );
        assert!(source.contains(&key), "variant {index}: {source}");
        if index % 2 == 0 {
            assert!(
                source.contains(&format!("foo{index} bar{index}")),
                "variant {index}: {source}"
            );
        } else {
            assert!(source.contains("![x](u)"), "variant {index}: {source}");
        }
    }
}
