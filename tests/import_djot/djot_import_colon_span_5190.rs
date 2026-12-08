//! carve-rs#5190: `::` is not a Djot symbol (djot.js `:[\w_+-]+:`), so word attributes take the whole run.
use carve::api::{Carve, ImportFormat, ImportOptions};

fn import(source: &str) -> String {
    Carve::new()
        .import_document(source, &ImportOptions::new(ImportFormat::Djot))
        .expect("the import succeeds")
        .source
}

#[test]
fn three_colons_take_the_attributes() {
    assert_eq!(import(":::{.note}\nx\n:::\n"), "[:::]{.note}\nx\n\\:::\n");
}

#[test]
fn colon_runs_around_a_word_take_the_attributes() {
    assert_eq!(import("a::{.c}\n"), "[a::]{.c}\n");
    assert_eq!(import("::x{.c}\n"), "[::x]{.c}\n");
    assert_eq!(import("- :::{#i}\n"), "- [:::]{#i}\n");
}

#[test]
fn a_named_symbol_is_unchanged() {
    assert_eq!(import(":a:{.c}\n"), "\\:a\\:\n");
}
