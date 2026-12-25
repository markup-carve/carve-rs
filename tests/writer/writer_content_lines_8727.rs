//! C2-W-088, C2-W-092, carve#8727: each line of a missing node that would end it takes a backslash, also behind another
//! one.

use crate::written_source::{is_loss, written_as};
use carve::api::{self, Carve, FormatOptions, ImportOptions};

fn format(source: &str) -> String {
    let written = Carve::new().format(source, &FormatOptions::default());
    written.expect("a format")
}

/// Imports `html` as `source`, and `fmt` keeps both.
fn check(html: &str, source: &str) {
    let result = api::import_document(html, &ImportOptions::default()).expect("an import");
    assert_eq!(written_as(&result.source, source), source, "{html}");
    assert_eq!(format(&result.source), result.source, "{html}");
    assert_eq!(format(source), source);
    let losses = result
        .diagnostics
        .iter()
        .filter(|d| is_loss(d.code.as_str()));
    assert_eq!(losses.count(), 0, "{html}");
}

#[test]
fn two_lines_of_a_node_each_take_a_backslash() {
    for (html, source) in [
        (
            "<h2><span class=k>a\n```\n::: d</span></h2>",
            "== [a\n   \\```\n   \\::: d]{.k}\n",
        ),
        (
            "<ul><li><h3><span class=k>a\n1. r\n1. r</span></h3></li></ul>",
            "- === [a\n      1\\. r\n      1\\. r]{.k}\n",
        ),
        (
            "<dl><dt><span class=k>a\n```\n::: d</span></dt><dd>d</dd></dl>",
            ":: [a\n   \\```\n   \\::: d]{.k}\n: d\n",
        ),
        (
            "<h2><span class=k>x <b>a\n```\n%% c</b></span></h2>",
            "== [x *a\n   \\```\n   \\%% c*]{.k}\n",
        ),
    ] {
        check(html, source);
    }
}

#[test]
fn a_line_that_opens_nothing_there_is_kept_as_authored() {
    let html = "<h2><span class=k>a\n# h\n| x |\n1. r\n| x |</span></h2>";
    let source = "== [a\n   # h\n   \\| x |\n   1. r\n   \\| x |]{.k}\n";
    let result = api::import_document(html, &ImportOptions::default()).expect("an import");
    assert_eq!(result.source.replace('\\', ""), source.replace('\\', ""));
    assert_eq!(format(&result.source), result.source);
    assert_eq!(format(source), source);
}

#[test]
fn the_whole_line_decides() {
    for (html, source) in [
        (
            "<h2><span class=k>a\n| x |</span> |</h2>",
            "== [a\n   \\| x |]{.k} |\n",
        ),
        (
            "<h2><b><span class=k>a\n| x |</span></b> |</h2>",
            "== *[a\n   \\| x |]{.k}* |\n",
        ),
        (
            "<h2><span class=k>a\n```\n| x |</span> |</h2>",
            "== [a\n   \\```\n   \\| x |]{.k} |\n",
        ),
        (
            "<h2><span class=k>a\n| x |\n***<br>b</span></h2>",
            "== [a\n   \\| x |\n   ***\\\n   b]{.k}\n",
        ),
    ] {
        check(html, source);
    }
}

#[test]
fn a_line_that_opens_no_block_stays_bare() {
    for source in [
        "== [a\n   \\| x |\n   ***]{.k}\n",
        "== [x /a\n   \\| x |\n   ***/]{.k}\n",
        "- ::: note\n  == [a\n     1. r\n     \\| x |\n     b]{.k}\n  :::\n",
    ] {
        assert_eq!(format(source), source);
    }
}
