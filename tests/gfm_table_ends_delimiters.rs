//! GFM import table ends and delimiter rows, from carve-js reference cases.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn assert_cases(group: &str, cases: &[(&str, &str)]) {
    let host = Carve::new();
    for &(source, expected) in cases {
        let actual = host
            .import_from(
                source,
                ImportFormat::Gfm,
                &ImportOptions::default(),
                &LossOptions::default(),
            )
            .unwrap_or_else(|error| panic!("{group}: {source:?}: {error}"))
            .source;
        assert_eq!(actual, expected, "{group}: {source:?}");
    }
}

#[test]
fn block_start_ends_the_table() {
    assert_cases(
        "block start ends the table (league/commonmark#1180)",
        &[
            (
                "| a | b |\n| - | - |\n| 1 | 2 |\n> q | r\n",
                "|= a |= b |\n| 1 | 2 |\n\n> q | r\n",
            ),
            (
                "| a | b |\n| - | - |\n- l | m\n",
                "|= a |= b |\n\n- l | m\n",
            ),
            (
                "| a | b |\n| - | - |\n# h | x\n",
                "|= a |= b |\n\n= h | x\n",
            ),
            (
                "| a | b |\n| - | - |\n1. o | p\n",
                "|= a |= b |\n\n. o | p\n",
            ),
            (
                "| a | b |\n| - | - |\n```\nc\n```\n",
                "|= a |= b |\n\n```\nc\n```\n",
            ),
            ("| a | b |\n| - | - |\n***\n", "|= a |= b |\n\n***\n"),
        ],
    );
}

#[test]
fn indented_delimiter_row() {
    assert_cases(
        "indented delimiter row (league/commonmark#1187)",
        &[
            ("| a | b |\n   | - | - |\n", "|= a |= b |\n"),
            ("| a | b |\n    | - | - |\n", "\\| a | b |\n\\| - | - |\n"),
            ("   | a | b |\n| - | - |\n", "|= a |= b |\n"),
            (
                "    | a | b |\n| - | - |\n",
                "```\n| a | b |\n```\n\n\\| - | - |\n",
            ),
        ],
    );
}

#[test]
fn not_a_delimiter_row() {
    assert_cases(
        "not a delimiter row (pulldown-cmark#1191, #1194)",
        &[
            ("| a | b |\n|- -| - |\n", "\\| a | b |\n\\|- -| - |\n"),
            ("| a |\n| -- - |\n", "\\| a |\n\\| -\\- - |\n"),
            ("| a | b |\n|: -| - |\n", "\\| a | b |\n\\|: -| - |\n"),
        ],
    );
}
