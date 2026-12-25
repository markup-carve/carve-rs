//! C2-W-088 (carve-rs#6240): a line of a paragraph takes a backslash only where the bare text starts a block.
use crate::written_source::written_as;
use carve::api::{self, Carve, FormatOptions, ImportOptions};

fn import(html: &str) -> String {
    let imported = api::import_document(html, &ImportOptions::default()).unwrap();
    let formatted = Carve::new()
        .format(&imported.source, &FormatOptions::default())
        .unwrap();
    assert_eq!(formatted, imported.source, "{html}");
    imported.source
}

#[test]
fn a_heading_sign_inside_a_paragraph_stays_bare() {
    let html = "<span class=k>\n\n# h\n| x |\n<em>e</em>\n[[]]";
    let expected = "[\n# h\n\\| x |\n/e/\n\\[\\[\\]\\]]{.k}\n";
    assert_eq!(written_as(&import(html), expected), expected);
}

/// A `|` row interrupts the paragraph, the line before it does not.
#[test]
fn only_the_line_that_interrupts_takes_the_backslash() {
    for line in ["# h", "## h", "- r", "1. r", "> q"] {
        let html = format!("<span class=k>a\n{line}\n| x |\n[[]]</span>");
        let expected = format!("[a\n{line}\n\\| x |\n\\[\\[\\]\\]]{{.k}}\n");
        assert_eq!(written_as(&import(&html), &expected), expected);
    }
}

/// Behind a row the next line starts a block of its own, so the bare parse reports it as well.
#[test]
fn the_line_behind_a_row_takes_the_backslash() {
    for (lines, written) in [
        ("| x |\n# h", "\\| x |\n\\# h"),
        ("- r\n| x |\n- s", "- r\n\\| x |\n\\- s"),
        ("| x |\n# h\n- r", "\\| x |\n\\# h\n\\- r"),
        ("| x |\n> q\n# h", "\\| x |\n\\> q\n# h"),
        ("| x |\ny\n# h", "\\| x |\ny\n# h"),
    ] {
        let html = format!("<span class=k>a\n{lines}\n[[]]</span>");
        let expected = format!("[a\n{written}\n\\[\\[\\]\\]]{{.k}}\n");
        assert_eq!(written_as(&import(&html), &expected), expected);
    }
}

/// At the content column of an item a list marker interrupts a paragraph, a heading sign does not.
#[test]
fn a_list_marker_in_an_item_takes_the_backslash() {
    let html = "<ul><li><span class=k>a\n# h\n- r\n[[]]</span></li></ul>";
    let expected = "- [a\n  # h\n  \\- r\n  \\[\\[\\]\\]]{.k}\n";
    assert_eq!(written_as(&import(html), expected), expected);
}

/// The row inside the span on the line of the list marker is not the line of the marker.
#[test]
fn a_later_line_inside_a_node_says_nothing_about_its_first_line() {
    let html =
        "<span class=k>x {=x <sub>p</sub>\n> q\n- r <span class=a>[[ w\n| x |\n</span></span>";
    let source = import(html);
    assert!(source.contains("\n> q\n- r [\\[\\[ w\n\\| x |"), "{source}");
}

/// A term and a caption keep the content column of the item around them; a quote and a div start their own.
#[test]
fn a_block_inside_an_item_keeps_its_column() {
    for (html, expected) in [
        (
            "<ul><li><dl><dt><b>a\n- r</b></dt><dd>b</dd></dl></li></ul>",
            "- :: *a\n     \\- r*\n  : b\n",
        ),
        (
            "<ul><li><table><caption><b>a\n- r</b></caption><tr><td>x</td></tr></table></li></ul>",
            "- | x |\n  ^ *a\n    \\- r*\n",
        ),
        (
            "<ul><li><blockquote><b>a\n- r\n| x |\n[[]]</b></blockquote></li></ul>",
            "- > *a\n  > - r\n  > \\| x |\n  > [[]]*\n",
        ),
    ] {
        assert_eq!(import(html), expected);
    }
}

/// C2-W-088 (carve#8698): a line that starts a block behind a row reports its kind, which reaches the lines before it.
#[test]
fn the_kind_of_a_line_behind_a_row_reaches_the_lines_before_it() {
    for (lines, written) in [
        ("# h\n| x |\n# t", "\\# h\n\\| x |\n\\# t"),
        ("- r\n# h\n| x |\n# t", "- r\n\\# h\n\\| x |\n\\# t"),
        ("- r\n| x |\n- s", "\\- r\n\\| x |\n\\- s"),
        ("# h\n| x |\ny\n# t", "# h\n\\| x |\ny\n# t"),
        ("# h\n| x |\n- s", "# h\n\\| x |\n\\- s"),
    ] {
        let html = format!("<span class=k>a\n{lines}</span>");
        assert_eq!(import(&html), format!("[a\n{written}]{{.k}}\n"));
    }
    // The spelling of a strong or an emphasis keeps the earlier line bare, as in carve-js.
    assert_eq!(
        import("<b>a\n# h\n| x |\n# t</b>"),
        "*a\n# h\n\\| x |\n\\# t*\n"
    );
}
