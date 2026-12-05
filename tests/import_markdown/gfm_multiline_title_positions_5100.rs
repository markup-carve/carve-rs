//! A continued link title must not shift later inline assessment positions.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn constructs(input: &str) -> (String, Vec<(String, usize)>) {
    let imported = Carve::new()
        .import_from(
            input,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("GFM import");
    let rows = imported
        .diagnostics
        .iter()
        .filter(|entry| {
            matches!(
                entry.code.as_str(),
                "markdown-link" | "markdown-literal-autolink" | "markdown-code-text"
            )
        })
        .map(|entry| {
            (
                entry.code.to_string(),
                entry.assessment.as_ref().expect("assessment").source_line,
            )
        })
        .collect();
    (imported.source, rows)
}

fn link(line: usize) -> (String, usize) {
    ("markdown-link".to_string(), line)
}

fn code(line: usize) -> (String, usize) {
    ("markdown-code-text".to_string(), line)
}

#[test]
fn ticket_reproduction() {
    let (source, rows) = constructs("[a](/u \"t\nitle\") then\n[b](/v) and `c` here\n");
    assert_eq!(source, "[a](/u \"t itle\") then\n[b](/v) and `c` here\n");
    assert_eq!(rows, [link(1), link(3), code(3)]);
}

#[test]
fn following_inlines_use_physical_lines_in_containers() {
    for (input, expected) in [
        (
            "[a](/u\n \"title\") then\n[b](/v) and `c`\n",
            vec![link(1), link(3), code(3)],
        ),
        (
            "> [a](/u \"t\n> itle\") then\n> [b](/v) and `c`\n",
            vec![link(1), link(3), code(3)],
        ),
        (
            "> [a](/u\n> \"title\") then\n> [b](/v) and `c`\n",
            vec![link(1), link(3), code(3)],
        ),
        (
            "- [a](/u \"t\n  itle\") then\n  [b](/v) and `c`\n",
            vec![link(1), link(3), code(3)],
        ),
        (
            "> - [a](/u \"t\n>   itle\") then [b](/v) and `c`\n",
            vec![link(1), link(2), code(2)],
        ),
        (
            "> - [a](/u \"t\n>    i\n>    tle\") then [b](/v) and `c`\n",
            vec![link(1), link(3), code(3)],
        ),
        (
            "[a](/u \"t\nitle\") then [b](/v) and `c`\n",
            vec![link(1), link(2), code(2)],
        ),
        (
            "[a](/u \"t\nitle\") [b](/v \"q\nmore\") then\n[c](/w)\n",
            vec![link(1), link(2), link(4)],
        ),
    ] {
        let (_, rows) = constructs(input);
        assert_eq!(rows, expected, "{input:?}");
    }
}

#[test]
fn ordinary_link_positions_stay_put() {
    let (_, rows) = constructs("[a](/u \"title\") and [b](/v) `c`\n");
    assert_eq!(rows, [link(1), link(1), code(1)]);
}

#[test]
fn setext_heading_links_keep_physical_lines() {
    for (input, expected) in [
        (
            "[a](/u \"t\nitle\") then\n[b](/v)\n---\n",
            vec![link(1), link(3)],
        ),
        (
            "[a](/u \"t\nitle\") then [b](/v)\n---\n",
            vec![link(1), link(2)],
        ),
    ] {
        let (_, rows) = constructs(input);
        assert_eq!(rows, expected, "{input:?}");
    }
}

#[test]
fn nearby_brackets_do_not_change_a_literal_autolink() {
    let (_, rows) = constructs("[a](/u \"t\nitle\") [] www.a.com\n");
    assert_eq!(rows, [link(1), ("markdown-literal-autolink".into(), 2)]);
}

#[test]
fn unused_footnote_reparse_keeps_link_positions() {
    let (_, rows) = constructs("[a](/u \"t\nitle\") then\n[b](/v)\n\n[^x]: note\n");
    assert_eq!(rows, [link(1), link(3)]);
}

#[test]
fn escaped_line_feed_in_title_still_shifts_later_links() {
    let (_, rows) = constructs("[a](/u \"t\\\nitle\") then [b](/v)\n");
    assert_eq!(rows, [link(1), link(2)]);
}
