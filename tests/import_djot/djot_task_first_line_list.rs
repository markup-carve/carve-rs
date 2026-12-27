//! A list that a task's first line opens holds a later line only right of its marker column there.
//! The expected sources are those of carve-js.

use carve::api::{Carve, ImportFormat, ImportOptions};

fn source(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .unwrap()
        .source
}

#[test]
fn a_line_up_to_the_marker_column_leaves_the_list() {
    for (line, written) in [
        ("t", "t"),
        ("> q", "> q"),
        ("1. d", ". d"),
        ("***", "***"),
        ("# h", "= h"),
    ] {
        for indent in 4..=6 {
            let input = format!("- [ ] - b\n\n  - c\n\n{:indent$}{line}\n", "");
            assert_eq!(
                source(&input),
                format!("- [ ] - b\n\n  - c\n\n  {written}\n"),
                "{input}"
            );
        }
    }
}

#[test]
fn a_line_past_the_marker_column_stays_in_the_list() {
    assert_eq!(
        source("- [ ] - b\n\n  - c\n\n       t\n"),
        "- [ ] - b\n\n  - c\n\n    t\n"
    );
}

#[test]
fn a_note_is_measured_from_its_column_too() {
    for (line, written) in [("t", "t"), ("# h", "= h")] {
        assert_eq!(
            source(&format!("- [ ] [^n]: b\n\n      {line}\n")),
            format!("- [ ] {written}\n\n[^n]: b\n")
        );
    }
}

#[test]
fn a_container_in_a_note_is_measured_from_its_column_too() {
    for (input, expected) in [
        (
            "- [ ] [^n]: - b\n          # h\n\ncall[^n]\n",
            "- [ ] %%\n\n[^n]: - b\n\n  {#h}\n  = h\n\ncall[^n]\n",
        ),
        (
            "- [ ] [^n]: - b\n             # h\n\ncall[^n]\n",
            "- [ ] %%\n\n[^n]: - b\n        # h\n\ncall[^n]\n",
        ),
        (
            "- [ ] [^n]: - - b\n              # h\n\ncall[^n]\n",
            "- [ ] %%\n\n[^n]: - - b\n\n        {#h}\n        = h\n\ncall[^n]\n",
        ),
        (
            "- [ ] - [^n]: - b\n            # h\n\ncall[^n]\n",
            "- [ ] - %%\n\n[^n]: - b\n\n  {#h}\n  = h\n\ncall[^n]\n",
        ),
        (
            "- [ ] [^n]: [^m]: b\n           # h\n\ncall[^n]\n",
            "- [ ] %%\n\n[^n]: {#h}\n  = h\n\n[^m]: b\n\ncall[^n]\n",
        ),
        (
            "- [ ] [^n]: : b\n           # h\n\ncall[^n]\n",
            "- [ ] %%\n\n[^n]: :: b\n      : %%\n\n      {#h}\n      = h\n\ncall[^n]\n",
        ),
        (
            "> - [ ] [^n]: y\n    >     ***\n\ncall[^n]\n",
            "> - [ ] %%\n\n[^n]: y\n  \\***\n\ncall[^n]\n",
        ),
    ] {
        assert_eq!(source(input), expected, "{input}");
    }
}
