//! carve-rs#5347, carve-rs#5350: GFM import of a note nobody calls. Expected values
//! are carve-js main, carve-php main and carve-rs 0.1.14.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn import(source: &str) -> carve::api::Imported {
    Carve::new()
        .import_from(
            source,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap_or_else(|error| panic!("{source:?}: {error}"))
}

fn check(cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        assert_eq!(import(source).source, *expected, "{source:?}");
    }
}

#[test]
fn a_contained_note_keeps_every_block() {
    check(&[
        ("> [^b]: fake\n>\n>     two\n", ">\n\n[^b]: fake\n\n  two\n"),
        (
            "> - Para\n>   [^b]: fake\n>\n>         two\n",
            "> - Para\n\n[^b]: fake\n\n  two\n",
        ),
        (
            "- Para\n  [^x]: fake\n\n  \t  more\n",
            "- Para\n\n[^x]: fake\n\n  more\n",
        ),
        (
            "> [^x]: ~~~\n>     [a]: /u\n>     ~~~\n",
            ">\n\n[^x]: ```\n  [a]: /u\n  ```\n",
        ),
        (
            "- [^x]: ````\n      [a]: /u\n      ````\n",
            "- %%\n\n[^x]: ```\n  [a]: /u\n  ```\n",
        ),
    ]);
}

#[test]
fn a_line_that_continues_a_quoted_note_is_no_definition() {
    check(&[(
        "- > [^x]: fake\n  > [a]: /u\n\n[a]: /v\n",
        "- >\n\n[^x]: fake\n  [a]: /u\n\n[a]: /v\n",
    )]);
}

#[test]
fn a_definition_in_the_fence_of_a_note_is_code() {
    check(&[
        (
            "[^x]: ```\n    [^y]: N\n    ```\n\nX\n",
            "X\n\n[^x]: ```\n  [^y]: N\n  ```\n",
        ),
        // The fence ends with the note, and holds the blank line before the next block.
        (
            "[^x]: ```\n    [^y]: N\n\nX\n",
            "X\n\n[^x]: ```\n  [^y]: N\n\n  ```\n",
        ),
    ]);
}

#[test]
fn a_note_on_the_marker_line_of_a_called_note_is_kept() {
    check(&[(
        "[^x]: [^y]: N\n\nX[^x]\n",
        "X[^x]\n\n[^x]: {%%}\n\n[^y]: N\n",
    )]);
}

#[test]
fn a_denied_destination_is_reported_as_in_a_called_note() {
    let imported = import("[^n]: [link][r]\n\n[r]: javascript:x\n");
    assert_eq!(imported.source, "[^n]: link\n");
    let codes: Vec<_> = imported
        .diagnostics
        .iter()
        .filter(|entry| entry.channel == "render-loss")
        .map(|entry| entry.code.as_str())
        .collect();
    assert_eq!(codes, ["import-destination-denied"]);
}
