//! carve-rs#5387: an escaped closing title delimiter does not finish a GFM link.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn imported(source: &str) -> String {
    Carve::new()
        .import_from(
            source,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn an_escaped_closing_quote_leaves_the_link_as_text() {
    assert_eq!(
        imported("[t](/u \"C:\\dir\\\")\n"),
        "\\[t](/u \\\"C:\\dir\\\")\n"
    );
}

#[test]
fn an_escaped_closing_quote_leaves_a_definition_as_text() {
    assert_eq!(
        imported("[t]: /u \"C:\\dir\\\"\n\n[t]\n"),
        "\\[t]: /u \\\"C:\\dir\\\"\n\n[t]\n"
    );
}

#[test]
fn a_valid_escaped_quote_inside_a_title_stays_a_link() {
    assert_eq!(
        imported("[t](/u \"C:\\dir\\\" tail\")\n"),
        "[t](/u \"C:\\dir\\\" tail\")\n"
    );
}

#[test]
fn malformed_titles_keep_their_source_in_sibling_places() {
    let cases = [
        ("[t](/u 'x\\')\n", "\\[t](/u \\'x\\')\n"),
        ("![t](/u \"x\\\")\n", "!\\[t](/u \\\"x\\\")\n"),
        ("> [t](/u \"x\\\")\n", "> \\[t](/u \\\"x\\\")\n"),
        ("- [t](/u \"x\\\")\n", "- \\[t](/u \\\"x\\\")\n"),
        ("> [t]: /u \"x\\\"\n> [t]\n", "> [t]: /u \\\"x\\\"\n> [t]\n"),
        ("- [t]: /u \"x\\\"\n  [t]\n", "- [t]: /u \\\"x\\\"\n  [t]\n"),
        (
            "X[^n]\n\n[^n]: [t]: /u \"x\\\"\n    [t]\n",
            "X[^n]\n\n[^n]: [t]: /u \\\"x\\\"\n  [t]\n",
        ),
    ];
    for (source, expected) in cases {
        assert_eq!(imported(source), expected, "{source:?}");
    }
}

#[test]
fn valid_titles_and_code_stay_unchanged() {
    let cases = [
        ("[t]: /u \"x\\\"y\"\n\n[t]\n", "[t]\n\n[t]: /u \"x\\\"y\"\n"),
        ("```\n[t](/u \"x\\\")\n```\n", "```\n[t](/u \"x\\\")\n```\n"),
    ];
    for (source, expected) in cases {
        assert_eq!(imported(source), expected, "{source:?}");
    }
}

#[test]
fn a_later_label_on_the_line_does_not_hide_an_earlier_link() {
    assert_eq!(
        imported("[a](/v) [b]: /u \"x\\\"\n"),
        "[a](/v) [b]: /u \\\"x\\\"\n"
    );
}

#[test]
fn a_paragraph_continuation_does_not_open_a_definition() {
    assert_eq!(
        imported("[a]: /v\n\ntext\n[a]: /u \"x\\\"\n"),
        "text\n[a]: /u \\\"x\\\"\n\n[a]: /v\n"
    );
}

#[test]
fn balanced_parentheses_in_destinations_do_not_end_title_validation() {
    let cases = [
        ("[t](/u(a) \"x\\\")\n", "\\[t](/u(a) \\\"x\\\")\n"),
        (
            "[t]: /u(a) \"x\\\"\n\n[t]\n",
            "\\[t]: /u(a) \\\"x\\\"\n\n[t]\n",
        ),
        ("[t](/u(a) \"x\\\"y\")\n", "[t](/u(a) \"x\\\"y\")\n"),
    ];
    for (source, expected) in cases {
        assert_eq!(imported(source), expected, "{source:?}");
    }
}

#[test]
fn a_title_like_next_line_does_not_invalidate_a_definition_without_a_title() {
    for source in [
        "[a]: /u\n\"x\\\"\n\n[a]\n",
        "[a]: /u\n  \"x\\\"\n\n[a]\n",
        "[a]: /u  \n\"x\\\"\n\n[a]\n",
        "[a]: /u\t\n\"x\\\"\n\n[a]\n",
        "[a]: /u\r\n\"x\\\"\r\n\r\n[a]\r\n",
    ] {
        assert_eq!(
            imported(source),
            "\\\"x\\\"\n\n[a]\n\n[a]: /u\n",
            "{source:?}"
        );
    }
    assert_eq!(
        imported("> [a]: /u\n> \"x\\\"\n>\n> [a]\n"),
        "> \\\"x\\\"\n>\n> [a]\n\n[a]: /u\n"
    );
    assert_eq!(
        imported("- [a]: /u\n  \"x\\\"\n\n[a]\n"),
        "- \\\"x\\\"\n\n[a]\n\n[a]: /u\n"
    );
}
