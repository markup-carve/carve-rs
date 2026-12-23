//! Shapes 2 and 3 of carve-php#7729. The same rows stand in the carve-php and carve-js suites.
use carve::api::{Carve, FormatOptions, ParseOptions, WriteOptions};

fn format(source: &str) -> String {
    Carve::new()
        .format_with_diagnostics(source, &FormatOptions::default())
        .expect("format")
        .source
}

/// C2-W-088, C2-I-089.
#[test]
fn a_leading_caret_behind_a_text_note_stays_bare() {
    let carve = Carve::new();
    for (source, expected) in [
        ("![%%^[[\\^[^]](u)\n", "![%%^[[^[^]](u)\n"),
        ("![^[[\\^[%%]](u)\n", "![^[[^[%%]](u)\n"),
        ("^[a [\\^[b]](/u) z\n", "^[a [^[b]](/u) z\n"),
        ("^[a [\\^[b] c]{.x}\n", "^[a [^[b] c]{.x}\n"),
        ("x ^[a *s* [\\^[b]](/u) *t*\n", "x ^[a *s* [^[b]](/u) *t*\n"),
        // The backslash of another construct stays.
        ("^[a [\\^[b]](/u) \\*t*\n", "^[a [^[b]](/u) \\*t*\n"),
        // No escape is left where the bare text reads back.
        (
            "*s* ^\\[a [\\^[b] c](u \"t\") [^[b]](/u)\n",
            "*s* ^[a [^[b] c](u \"t\") [^[b]](/u)\n",
        ),
        (
            "^[/i/ [\\^b]{.x} [^[b]](/u)\n",
            "^[/i/ [^b]{.x} [^[b]](/u)\n",
        ),
        // A later inline sequence without a note does not count, and an escaped opener goes with the caret it needed.
        (
            "- ^[a [\\^[b]](/u) z\n\n- a [\\^[b]](/u) z\n",
            "- ^[a [^[b]](/u) z\n\n- a [\\^[b]](/u) z\n",
        ),
        (
            "^[a [^[b]](u) [^[b]](u) \\*t*\n",
            "^[a [^[b]](u) [^[b]](u) \\*t*\n",
        ),
        // Without the note, or with a note that closes before it, the caret needs its backslash.
        ("a [\\^[b]](/u) z\n", "a [\\^[b]](/u) z\n"),
        ("^[a] [\\^[b]](/u) z\n", "^[a] [\\^[b]](/u) z\n"),
    ] {
        assert_eq!(format(source), expected, "{source:?}");
        assert_eq!(format(expected), expected);
        let tree = carve
            .parse(source, &ParseOptions::default())
            .expect("parse");
        let written = carve
            .write_with_diagnostics(&tree, &WriteOptions::default())
            .expect("write");
        assert_eq!(written.source, expected, "the tree of {source:?}");
        assert!(written.diagnostics.is_empty(), "{source:?}");
    }
}

#[test]
fn braces_around_a_comment_or_code_format_as_in_the_other_engines() {
    assert_eq!(format("> > {%\r%}\r"), "> > {% \r %}\r\n");
    assert_eq!(format("> >`=``}`}`\n"), "> >`=``}`}`\n");
}
