//! Ports of carve-js dfd3ef3e (carve#7226) and 6395cb41 (carve#7246,
//! carve#7248, carve#7249, carve-js#6030).

use carve::api::{self, ParseOptions, json::call};
use carve::export::{self, ExportOptions};
use serde_json::{Value, json};

fn markdown(source: &str) -> String {
    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    export::to_markdown(&tree, &ExportOptions::default())
        .unwrap()
        .output
}

#[test]
fn raw_block_restores_the_01_blank_run() {
    assert_eq!(markdown("```=html\nb\n\n```\n\nafter"), "b\n\nafter\n");
}

#[test]
fn raw_block_keeps_one_blank_line_across_1000_payloads() {
    let first = [
        "a", "b", "word", "42", "é", "&", "<b>", "one two", "x-y", "end",
    ];
    let last = [
        "after",
        "tail",
        "word",
        "42",
        "é",
        "next",
        "x-y",
        "two words",
        "end",
        "z",
    ];
    let mut checked = 0;
    for value in first {
        for blanks in 0..10 {
            for next in last {
                let source = format!("```=html\n{value}\n{}```\n\n{next}", "\n".repeat(blanks));
                let escaped = value
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;");
                assert_eq!(
                    markdown(&source),
                    format!("{escaped}\n\n{next}\n"),
                    "{source:?}"
                );
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 1000);
}

#[test]
fn raw_block_keeps_the_separator_in_adjacent_and_nested_blocks() {
    for (source, expected) in [
        (
            "> ```=html\n> b\n> \n> ```\n> \n> after",
            "> b\n>\n>\n> after\n",
        ),
        (
            "before\n\n```=html\nb\n\n```\n\nafter",
            "before\n\nb\n\nafter\n",
        ),
    ] {
        assert_eq!(markdown(source), expected, "{source:?}");
    }
}

#[test]
fn raw_block_keeps_the_01_quote_blank_count() {
    for blanks in 0..4 {
        let source = format!("> ```=html\n> b\n{}> ```\n>\n> after", ">\n".repeat(blanks));
        assert_eq!(
            markdown(&source),
            format!("> b\n{}> after\n", ">\n".repeat(blanks + 1)),
            "{source:?}"
        );
    }
}

#[test]
fn writes_the_effective_title_of_definitions_and_autolinks() {
    for (source, expected) in [
        ("[a][r]\n\n[r]: /u {title=\"T\"}\n", "[a](/u \"T\")\n"),
        ("![a][r]\n\n[r]: /u {title=\"T\"}\n", "![a](/u \"T\")\n"),
        (
            "<https://x>{title=\"T\"}\n",
            "[https://x](https://x \"T\")\n",
        ),
        ("<https://x>{title=\"\"}\n", "[https://x](https://x \"\")\n"),
        ("<a@b.c>{title=\"T\"}\n", "[a@b.c](mailto:a@b.c \"T\")\n"),
    ] {
        assert_eq!(markdown(source), expected, "{source:?}");
    }
}

#[test]
fn keeps_literal_entity_text_in_titles() {
    for (source, expected) in [
        ("![a](/i \"a&#124;b\")\n", "![a](/i \"a&amp;#124;b\")\n"),
        ("[a](/u \"a&#124;b\")\n", "[a](/u \"a&amp;#124;b\")\n"),
        ("[a](/u \"a&amp;b\")\n", "[a](/u \"a&amp;amp;b\")\n"),
        (
            "<https://x>{title=\"a&#124;b\"}\n",
            "[https://x](https://x \"a&amp;#124;b\")\n",
        ),
    ] {
        assert_eq!(markdown(source), expected, "{source:?}");
    }
}

#[test]
fn literal_title_survives_gfm_reimport() {
    let exported = markdown("![a](/i \"a&#124;b\")\n");
    let response: Value = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": "gfm", "source": exported}).to_string(),
    ))
    .unwrap();
    let source = response["ok"]["source"].as_str().unwrap();
    assert!(source.contains("a&#124;b"), "{source:?}");
}

#[test]
fn uses_the_resolved_column_alignment() {
    for (source, expected) in [
        (
            "{aligns=left}\n|={>} A |\n| a |\n",
            "| A |\n| ---: |\n| a |\n",
        ),
        (
            "{aligns=right}\n|={<} A |\n| a |\n",
            "| A |\n| :--- |\n| a |\n",
        ),
        (
            "{aligns=right}\n|={~} A |\n| a |\n",
            "| A |\n| :---: |\n| a |\n",
        ),
        (
            "{aligns=left,left}\n|= B |={>} A |\n| b | a |\n",
            "| B | A |\n| :--- | ---: |\n| b | a |\n",
        ),
        (
            "{aligns=right}\n|={>} A |\n| a |\n",
            "| A |\n| ---: |\n| a |\n",
        ),
    ] {
        assert_eq!(markdown(source), expected, "{source:?}");
    }
}

#[test]
fn keeps_one_block_gap_after_a_terminal_soft_break_in_a_mark() {
    for (source, expected) in [
        ("x{*a\n*}\n\ny\n", "x**a**\n\ny\n"),
        ("x{/a\n/}\n\ny\n", "x*a*\n\ny\n"),
        ("x{*a\n*}\n\n= y\n", "x**a**\n\n# y\n"),
        ("x{*a\n*}\n\n- y\n", "x**a**\n\n- y\n"),
        ("x{*a\n*}\n\ny\n\nz\n", "x**a**\n\ny\n\nz\n"),
    ] {
        assert_eq!(markdown(source), expected, "{source:?}");
    }
}
