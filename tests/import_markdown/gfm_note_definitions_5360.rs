//! carve-rs#5360: GFM import of a definition that opens the body of a note. Expected
//! values are carve-js main.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn check(format: ImportFormat, cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        let imported = Carve::new()
            .import_from(
                source,
                format,
                &ImportOptions::default(),
                &LossOptions::default(),
            )
            .unwrap_or_else(|error| panic!("{source:?}: {error}"));
        assert_eq!(imported.source, *expected, "{source:?}");
    }
}

#[test]
fn a_note_keeps_the_definition_that_opens_it() {
    check(
        ImportFormat::Gfm,
        &[
            ("[^x]: [^n]: inner\n", "[^x]: {%%}\n\n[^n]: inner\n"),
            ("[^x]: [r]: /z\n", "[^x]: {%%}\n\n[r]: /z\n"),
            (
                "c[^x]\n\n[^x]: [r]: /z\n",
                "c[^x]\n\n[^x]: {%%}\n\n[r]: /z\n",
            ),
            (
                "[^x]: [^n]: [r]: /z\n",
                "[^x]: {%%}\n\n[^n]: {%%}\n\n[r]: /z\n",
            ),
            ("> [^x]: [r]: /z\n", ">\n\n[^x]: {%%}\n\n[r]: /z\n"),
            (
                "c[^x]\n\n[^x]: [r]: /z\n    text\n",
                "c[^x]\n\n[^x]: text\n\n[r]: /z\n",
            ),
            ("para\n[^x]: [r]: /z\n", "para\n\n[^x]: {%%}\n\n[r]: /z\n"),
        ],
    );
}

#[test]
fn text_in_a_note_is_no_definition() {
    check(
        ImportFormat::Gfm,
        &[("[^x]: para\n    [r]: /z\n", "[^x]: para\n  [r]: /z\n")],
    );
}

#[test]
fn a_label_without_a_destination_is_no_definition() {
    check(
        ImportFormat::Gfm,
        &[
            ("[r]:\n\n[r]: /y\n", "[r]:\n\n[r]: /y\n"),
            ("[^n]: [r]:\n\n[r]: /y\n", "[^n]: [r]:\n\n[r]: /y\n"),
            (
                "[r]:\n[^m]: \"t\"\n\n[r]: /y\n",
                "[r]:\n\n[^m]: \\\"t\\\"\n\n[r]: /y\n",
            ),
        ],
    );
}

#[test]
fn a_definition_in_nested_containers_is_kept() {
    check(
        ImportFormat::Markdown,
        &[("> - > [r]: /z\n", "> - >\n\n[r]: /z\n")],
    );
}
