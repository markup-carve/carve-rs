//! carve#8963: a delimiter behind a bare mention, tag or abbreviation stands behind the last character of the name
//! (C2-I-047). It cannot open there, so it is no potential opener of a reported kind (C2-W-088).

use carve::api::{Carve, FormatOptions, TreeReadOptions, WriteOptions, decode_tree};

/// Each source is canonical, so `fmt` returns it unchanged.
fn keeps(source: &str) {
    let written = Carve::new()
        .format(source, &FormatOptions::default())
        .unwrap();
    assert_eq!(written, source);
}

#[test]
fn the_ticket_input_takes_no_extra_backslash() {
    keeps(concat!(
        "g[^f][[w]]{,s,}{,s,}[s]{#i}\n",
        "1. @u*b*#tag{.c}![i](u)[^f]`c`\\*{.c}\n",
        "2. {.c}\\*^[note]x<https://a.b>^[note]\n",
    ));
}

#[test]
fn a_delimiter_behind_a_name_stays_bare() {
    for source in [
        "@u*b* \\*d*\n",
        "#u/b/ \\/d/\n",
        "HTML*b* \\*d*\n\n*[HTML]: x\n",
    ] {
        keeps(source);
    }
}

#[test]
fn a_delimiter_that_can_open_still_takes_its_backslash() {
    for source in [
        "@u \\*b* \\*d*\n",
        "[s](u)\\*b* \\*d*\n",
        "@u{.c}\\*b* \\*d*\n",
    ] {
        keeps(source);
    }
}

/// A name that does not read back as itself is no edge for the text behind it: the writer adds no backslash there, and
/// the lost name keeps its report.
#[test]
fn a_name_that_does_not_read_back_changes_nothing() {
    let mention = r#"{"type":"mention","kind":"user","target":"u"}"#;
    for (names, expected) in [
        (
            format!(r#"{mention},{{"type":"tag","name":"t"}}"#),
            "\\*@u#t*-\n",
        ),
        (r#"{"type":"tag","name":"a/b"}"#.to_owned(), "\\*#a/b*-\n"),
    ] {
        let source = format!(
            r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":[{{"type":"text","value":"*"}},{names},{{"type":"text","value":"*-"}}]}}]}}"#
        );
        let tree = decode_tree(&source, &TreeReadOptions::default()).unwrap();
        let written = Carve::new()
            .write_with_diagnostics(&tree, &WriteOptions::default())
            .unwrap();
        assert_eq!(written.source, expected);
        assert!(!written.diagnostics.is_empty());
        keeps(expected);
    }
}
