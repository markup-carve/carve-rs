//! Whitespace of lint is a space, a tab or a line break (carve#8447, carve#8448, carve#8452, carve#8491).

use carve::lint::{LintOptions, lint};

fn findings(source: &str) -> Vec<(String, u32, u32)> {
    lint(source, &LintOptions::default())
        .iter()
        .map(|d| {
            let pos = d.pos.expect("a finding on source has a range");
            (d.code.to_string(), pos.start_offset, pos.end_offset)
        })
        .collect()
}

#[test]
fn only_the_whitespace_of_the_clauses_counts() {
    for (source, expected) in [
        (
            "---\ncarve:\u{feff}\n---",
            Some(("carve-version-unsupported", 10, 13)),
        ),
        (
            "---\ncarve:\u{c}\n---",
            Some(("carve-version-unsupported", 10, 11)),
        ),
        ("---\ncarve: 0.2\t\n---", None),
        ("<a\u{feff}>", None),
        ("<a\u{c}>", None),
        ("</a\u{c}>", None),
        ("<a\tb>", Some(("bare-html-tag", 0, 5))),
        ("||\n:\u{feff}a", None),
        ("||\n:\u{85}a", None),
        ("||\nTable\u{85}:", None),
        ("||\n:\ta", Some(("caption-looking-paragraph", 3, 4))),
        ("||\n: \u{feff}", Some(("caption-looking-paragraph", 3, 4))),
        ("/a\u{2003}", Some(("unclosed-inline-emphasis", 0, 1))),
        ("x\u{2003}/a b", None),
        ("x\u{a0}/a b", Some(("unclosed-inline-emphasis", 3, 4))),
        (":::\u{a0}", Some(("block-marker-as-text", 0, 5))),
    ] {
        let expected: Vec<_> = expected
            .into_iter()
            .map(|(code, start, end)| (code.to_owned(), start, end))
            .collect();
        assert_eq!(findings(source), expected, "{source:?}");
    }
}
