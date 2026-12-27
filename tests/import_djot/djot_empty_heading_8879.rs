//! carve#8879: an empty Djot heading inside a container is dropped with a report.

use carve::api::{Carve, ImportFormat, ImportOptions};

const DROPPED: &str = "import-structure-repaired warning render-loss: Empty heading dropped";
const WITH_ATTRIBUTES: &str =
    "import-structure-repaired warning render-loss: Empty HTML h1 with attributes dropped";
const AT_ROOT: &str =
    "structure-unspellable warning render-loss: Carve source cannot spell a heading node here";

fn imported(input: &str) -> (String, Vec<String>) {
    let result = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .unwrap();
    let losses = result
        .diagnostics
        .iter()
        .filter(|entry| entry.channel.as_str() != "import-assessment")
        .map(|entry| {
            format!(
                "{} {} {}: {}",
                entry.code.as_str(),
                entry.severity.as_str(),
                entry.channel.as_str(),
                entry.message
            )
        })
        .collect();
    (result.source, losses)
}

#[test]
fn each_empty_heading_in_a_container_is_reported_once() {
    for (input, count) in [
        ("- #\n", 1),
        ("a\n\n- #\n- b\n\n> #\n", 2),
        ("1. #\n", 1),
        ("- [ ] #\n", 1),
        ("- a\n\n  - ###\n", 1),
        ("> #\n", 1),
        ("> > ##\n", 1),
        ("> #\n>\n> ##\n>\n> a\n", 2),
        ("- > #\n", 1),
        ("::: note\n#\n:::\n", 1),
        (": a\n\n  #\n", 1),
        ("> # a\n", 0),
        ("> #a\n", 0),
        ("> \\#\n", 0),
    ] {
        assert_eq!(imported(input).1, vec![DROPPED; count], "{input}");
    }
}

#[test]
fn the_written_source_stays() {
    assert_eq!(imported("- #\n").0, "- %%\n");
    assert_eq!(
        imported("a\n\n- #\n- b\n\n> #\n").0,
        "a\n\n- %%\n- b\n\n>\n"
    );
}

#[test]
fn a_heading_reported_before_gets_no_second_entry() {
    for (input, entry) in [
        ("#\n", AT_ROOT),
        ("> {.x}\n> #\n", WITH_ATTRIBUTES),
        ("x[^1]\n\n[^1]: #\n", WITH_ATTRIBUTES),
    ] {
        assert_eq!(imported(input).1, [entry], "{input}");
    }
}
