//! 0.1 GFM abbreviation import port for carve#7065.
//! The abbreviation assertion comes from the 0.1.18
//! `MarkdownImportFixedPointTest::testImportUsesWriterSpellings`.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn gfm(source: &str) -> String {
    Carve::new()
        .import_from(
            source,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("GFM import")
        .source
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
fn nonbreaking_space_in_definition_expansion_is_preserved() {
    assert_eq!(gfm("*[A]: word\u{a0}\n"), "*[A]: word\u{a0}\n");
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
