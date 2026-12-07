//! Port of carve-js `import/test/djot-footnote-attributes-7561.test.ts` (carve#7561).

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

const MARKS: [&str; 12] = [
    "role=doc-noteref",
    "role=doc-backlink",
    "role=doc-endnotes",
    "role=doc-footnote",
    ".footnote-ref",
    ".footnoteRef",
    ".footnote-backref",
    ".footnote-back",
    ".footnotes",
    ".footnote",
    "data-footnote-ref",
    "data-footnote-backref",
];

/// Imports `expected` as Djot, where an attribute always has a value, and expects it back.
fn keeps(expected: &str, mark: &str) {
    let input = if mark.starts_with("data-") {
        expected.replace(&format!("{{{mark}}}"), &format!("{{{mark}=\"\"}}"))
    } else {
        expected.to_string()
    };
    let result = Carve::new()
        .import_from(
            &input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("the import succeeds");
    assert_eq!(result.source, expected);
    assert!(
        result.diagnostics.is_empty(),
        "{input}: {:?}",
        result.diagnostics
    );
}

#[test]
fn links_spans_and_superscripts_keep_footnote_like_attributes() {
    for mark in MARKS {
        for line in [
            "a [x](#n){M} b",
            "a [1](#fn1){M} b",
            "[x](#n){M}",
            "a [x]{M} b",
            "a {^[x](#n)^}{M} b",
            "a {^[x](#n){M}^} b",
            "a {^q [x](#n) r^}{M} b",
        ] {
            let line = line.replace('M', mark);
            keeps(&format!("{line}\n"), mark);
            keeps(&format!("p[^1]\n\n{line}\n\n[^1]: one\n"), mark);
        }
    }
}

#[test]
fn links_in_notes_keep_footnote_like_attributes() {
    for mark in MARKS {
        for body in [
            "one [z](#y){M}",
            "[z](#y){M}",
            "one [z](#fnref1){M} [w](#y){M}",
        ] {
            keeps(
                &format!("a[^1]\n\n[^1]: {}\n", body.replace('M', mark)),
                mark,
            );
        }
    }
}

#[test]
fn the_references_and_notes_of_the_same_document_are_read() {
    for source in [
        "a[^1] [x](#n){role=doc-noteref}\n\n[^1]: one [z](#y){.footnote-backref}\n",
        "[x](#fn1){#fnref1 role=doc-noteref}\n\na[^1]\n\n[^1]: one\n",
    ] {
        keeps(source, "");
    }
}

#[test]
fn a_note_reference_keeps_its_attributes_and_superscript() {
    for text in [
        "a[^1]{.footnote-backref} b",
        "a[^1]{#x} b",
        "a[^1]{#x .footnotes} b",
        "a[^1]{.x k=v} b",
        "a {^[^1]^} b",
        "a {^[^1]^}{.footnote-ref} b",
    ] {
        keeps(&format!("{text}\n\n[^1]: one\n"), "");
    }
}

/// carve-rs#5541: HTML attribute names fold case, so `ID=q` is the reference's id.
#[test]
fn a_note_reference_keeps_an_id_written_in_any_case_5541() {
    for (input, expected) in [
        ("[x](u){ID=q} a[^1]{ID=q}", "[x](u){#q} a[^1]{#q}"),
        ("a[^1]{Id=q}", "a[^1]{#q}"),
        ("a[^1]{ID=q k=v}", "a[^1]{#q k=v}"),
        ("a[^1]{id=a ID=b}", "a[^1]{#a}"),
    ] {
        let result = Carve::new()
            .import_from(
                &format!("{input}\n\n[^1]: one\n"),
                ImportFormat::Djot,
                &ImportOptions::default(),
                &LossOptions::default(),
            )
            .expect("the import succeeds");
        assert_eq!(
            result.source,
            format!("{expected}\n\n[^1]: one\n"),
            "{input}"
        );
        assert!(
            result.diagnostics.is_empty(),
            "{input}: {:?}",
            result.diagnostics
        );
    }
}
