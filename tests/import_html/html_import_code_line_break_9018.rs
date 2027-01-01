//! C2-M-030, C2-M-022, C2-M-045: a `<br>` is a line feed in `<pre>` and a space in a code span, and is not reported.
//! The cases of the cause `html-code-line-break` of the shared import fixtures, and their siblings (carve#9018).

use carve::api::{self, ImportOptions, Imported};

fn import(html: &str, raw_html: bool) -> Imported {
    let mut options = ImportOptions::default();
    options.raw_html = raw_html;
    api::import_document(html, &options).unwrap()
}

fn codes(imported: &Imported) -> Vec<&str> {
    let entries = imported.diagnostics.iter();
    entries.map(|entry| entry.code.as_str()).collect()
}

/// The import of `html` is `source`, and nothing is reported.
fn assert_silent(html: &str, source: &str) {
    let imported = import(html, false);
    assert_eq!(imported.source, source, "{html}");
    assert!(
        imported.diagnostics.is_empty(),
        "{html}: {:?}",
        imported.diagnostics
    );
}

#[test]
fn a_break_in_pre_is_a_line_feed() {
    for (html, source) in [
        ("<pre>a<br>b</pre>", "```\na\nb\n```\n"),
        ("<pre><code>a<br>b</code></pre>", "```\na\nb\n```\n"),
        (
            "<pre><code class=\"language-js\"><span>a<br></span>b</code></pre>",
            "```js\na\nb\n```\n",
        ),
        ("<pre>a<br>b<br></pre>", "```\na\nb\n```\n"),
        ("<pre>a<br></pre>", "```\na\n```\n"),
        ("<pre>a<br><br>b</pre>", "```\na\n\nb\n```\n"),
        ("<pre>a<br><br></pre>", "```\na\n\n```\n"),
        ("<pre>a<br>\nb</pre>", "```\na\n\nb\n```\n"),
        ("<pre>a\n<br>b</pre>", "```\na\n\nb\n```\n"),
        ("<pre><br>a</pre>", "```\n\na\n```\n"),
        ("<pre><br></pre>", "```\n\n```\n"),
        (
            "<pre><b><i>a<br title=\"t\"></i></b><u>b</u></pre>",
            "```\na\nb\n```\n",
        ),
        (
            "<pre>x<br><code>a<br>b</code><br>y</pre>",
            "```\na\nb\n```\n",
        ),
        (
            "<ul><li><pre>a<br>b</pre></li></ul>",
            "- ```\n  a\n  b\n  ```\n",
        ),
        (
            "<blockquote><pre>a<br>b</pre></blockquote>",
            "> ```\n> a\n> b\n> ```\n",
        ),
    ] {
        assert_silent(html, source);
    }
}

#[test]
fn a_break_in_a_code_span_is_a_space() {
    for (html, source) in [
        ("<p>x <code>a<br>b</code> y</p>", "x `a b` y\n"),
        ("<p><code>a<b><br></b>b</code></p>", "`a b`\n"),
        ("<p><code>a<br><br>b</code></p>", "`a  b`\n"),
        ("<h2><code>a<br>b</code></h2>", "== `a b`\n"),
        (
            "<table><tr><td><code>a<br>b</code></td></tr></table>",
            "| `a b` |\n",
        ),
    ] {
        assert_silent(html, source);
    }
}

/// A code span that holds only a `<br>` is content, so the break before it ends a line of the stanza.
#[test]
fn a_code_span_of_one_break_is_a_line_of_a_line_block() {
    let block = |code: &str| {
        format!(
            "<div class=\"line-block\" data-carve-line-block=\"\"><p>z<br><code>{code}</code></p></div>"
        )
    };
    assert_silent(&block("<br>"), "::: |\nz\n` `\n:::\n");
    assert_silent(&block("<b><br></b>"), "::: |\nz\n` `\n:::\n");
    assert_silent(&block("<b></b>"), "::: |\nz\\\n:::\n");
    let dropped = import(&block("<object><br></object>"), false);
    assert_eq!(dropped.source, "::: |\nz\\\n:::\n");
    assert_eq!(codes(&dropped), ["import-element-dropped"]);
}

#[test]
fn raw_elements_beside_a_break_are_reported_in_document_order() {
    let html = "<pre>a<br><style>s</style>b<br><!--c-->d<object>e<br>f</object></pre>";
    let dropped = import(html, false);
    assert_eq!(dropped.source, "```\na\nb\nd\n```\n");
    let foreign: Vec<_> = dropped
        .diagnostics
        .iter()
        .map(|entry| (entry.code.as_str(), entry.foreign_type.as_deref()))
        .collect();
    assert_eq!(
        foreign,
        ["style", "#comment", "object"].map(|name| ("import-element-dropped", Some(name)))
    );
}

#[test]
fn a_break_in_raw_content_that_is_kept_is_read() {
    let kept = import(
        "<pre>a<object>b<br><!--c-->c</object>d</pre><p><code>a<object>b<br>c</object></code></p>",
        true,
    );
    assert_eq!(kept.source, "```\nab\ncd\n```\n\n`ab c`\n");
    assert!(kept.diagnostics.is_empty(), "{:?}", kept.diagnostics);
}

#[test]
fn breaks_read_like_line_feeds_on_many_lines() {
    let lines: Vec<String> = (0..6000).map(|at| format!("line {at}")).collect();
    let of = |joint: &str| import(&format!("<pre>{}</pre>", lines.join(joint)), false).source;
    assert_eq!(of("<br>"), of("\n"));
}
