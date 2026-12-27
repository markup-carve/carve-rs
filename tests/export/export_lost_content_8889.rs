//! Empty code lines in plain text; a destination that ends in a backslash and long item numbers in Markdown.

use carve::api::{self, Carve};
use carve::export::{self, AnsiExportOptions, ExportOptions, Target};
use carve::options::RenderOptions;

fn export(target: Target, source: &str) -> String {
    let tree = Carve::new()
        .parse(source, &RenderOptions::default().parse_options())
        .unwrap();
    export::export_to(target, &tree, &ExportOptions::default())
        .unwrap()
        .output
}

fn check(target: Target, cases: &[(&str, &str)]) {
    for (source, written) in cases {
        assert_eq!(export(target, source), *written, "{source}");
    }
}

#[test]
fn plain_text_keeps_the_empty_lines_of_code() {
    check(
        Target::Plain,
        &[
            ("x\n\n```\n\na\n\n\nb\n```", "x\n\n\na\n\n\nb\n"),
            ("```txt\nA\n\n\nB\n```", "A\n\n\nB\n"),
            (
                "a\n\n```\n\n\n  A\n\n\n```\n\n\nb",
                "a\n\n\n\n  A\n\n\n\nb\n",
            ),
            ("- ```\n  A\n\n\n  B\n  ```", "- A\n\n\nB\n"),
            ("> ```\n> A\n>\n>\n> B\n> ```", "\"A\n\n\nB\"\n"),
            (
                "x[^n]\n\n[^n]: ```\n  A\n\n\n  B\n  ```",
                "x[n]\n\n[^n]: A\n\n\nB\n",
            ),
        ],
    );
}

#[test]
fn an_empty_code_line_of_a_later_block_in_an_item_takes_no_indent() {
    let written = export(
        Target::Plain,
        "- a\n\n  - b\n\n    ```\n    A\n\n\n    B\n    ```",
    );
    assert!(written.contains("A\n\n\n"), "{written:?}");
    assert!(!written.contains('\u{7f}'), "{written:?}");
    assert!(
        written
            .lines()
            .all(|line| line.is_empty() || !line.trim().is_empty()),
        "{written:?}"
    );
}

#[test]
fn a_code_block_of_a_table_cell_stays_on_one_line() {
    let tree = Carve::new()
        .parse("| x |", &RenderOptions::default().parse_options())
        .unwrap();
    let mut json: serde_json::Value = serde_json::from_str(&api::encode_tree(&tree)).unwrap();
    *json
        .pointer_mut("/children/0/children/0/children/0/children/0/children")
        .unwrap() = serde_json::json!([{ "type": "code_block", "value": "A\n\n\nB\n" }]);
    let tree = api::decode_tree(&json.to_string(), &api::TreeReadOptions::default()).unwrap();
    let written = export::export_to(Target::Plain, &tree, &ExportOptions::default()).unwrap();
    assert_eq!(written.output, "A B\n");
}

#[test]
fn plain_text_keeps_an_empty_code_line_before_blank_tails() {
    check(
        Target::Plain,
        &[
            ("```\nX\n\n   \n```", "X\n\n"),
            ("```\nX\n\n\t\n```", "X\n\n"),
            ("```\nX\n\n\t\n\t\t\n```", "X\n\n"),
            ("```\nX\n\n \n\n\t\n```", "X\n\n \n\n"),
            ("> ```\n> X\n>\n>    \n> ```", "\"X\n\"\n"),
            ("```\nX\n\n   \n```\n^ c", "X\n\nc\n"),
            ("```\n   \n\nX\n```", "   \n\nX\n"),
            ("```\nX\n\nY\n```", "X\n\nY\n"),
        ],
    );
}

#[test]
fn ansi_without_colors_keeps_the_layout() {
    for source in [
        "```\n  a\n  b\n```",
        "- ```\n    a\n    b\n  ```\n- c",
        "x[^n]\n\n[^n]: ```\n    a\n    b\n  ```",
        "```\na\n\n\n```",
        "|= H |= I |\n| *a* | `b` |\n\n> q\n\n= T\n",
    ] {
        let tree = Carve::new()
            .parse(source, &RenderOptions::default().parse_options())
            .unwrap();
        let mut options = AnsiExportOptions::default();
        let colored = export::to_ansi(&tree, &options).unwrap().output;
        options.use_colors = Some(false);
        let bare = export::to_ansi(&tree, &options).unwrap().output;
        let mut stripped = String::new();
        for (at, part) in colored.split("\x1b[").enumerate() {
            stripped.push_str(if at == 0 {
                part
            } else {
                part.split_once('m').unwrap().1
            });
        }
        assert_eq!(bare, stripped, "{source}");
    }
}

#[test]
fn markdown_closes_a_destination_that_ends_in_a_backslash() {
    check(
        Target::Markdown,
        &[
            (r"[a]: \\", "[a]: \\\\\n"),
            (r"[f](dir\\)", "[f](dir\\\\)\n"),
            (r"![f](dir\\)", "![f](dir\\\\)\n"),
            (r#"[f](dir\\ "t")"#, "[f](dir\\\\ \"t\")\n"),
        ],
    );
}

#[test]
fn markdown_keeps_items_past_the_nine_digits_of_a_marker() {
    check(
        Target::Markdown,
        &[(
            "999999999. one\n. two\n. three",
            "999999999. one\n1. two\n1. three\n",
        )],
    );
}

#[test]
fn markdown_escapes_a_link_text_that_reads_as_a_note() {
    check(
        Target::Markdown,
        &[("^[a [^1](u) c]", "[^1]\n\n[^1]: a [\\^1](u) c\n")],
    );
}
