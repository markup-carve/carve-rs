//! C2-M-052: a line break in an imported attribute value or title is read as a space (carve#7519).

use carve::api::{self, Carve, ImportFormat, ImportOptions, LossOptions};

const HINT: &str = "import-whitespace-normalized";

fn from_html(html: &str) -> (String, Vec<String>) {
    let result = api::import_document(html, &ImportOptions::default()).expect("import");
    (
        result.source,
        result
            .diagnostics
            .into_iter()
            .map(|d| d.code.to_string())
            .collect(),
    )
}

#[test]
fn a_line_break_in_an_html_attribute_value_is_a_space() {
    for (html, source) in [
        (
            "<p>x <span title=\"a@b\">t</span></p>",
            "x [t]{title=\"a b\"}\n",
        ),
        ("<p title=\"a@b\">x</p>", "{title=\"a b\"}\nx\n"),
        ("<p id=\"a@b\">x</p>", "{id=\"a b\"}\nx\n"),
        ("<h2 id=\"a@b\">x</h2>", "{id=\"a b\"}\n== x\n"),
        ("<p>x <b title=\"a@b\">t</b></p>", "x *t*{title=\"a b\"}\n"),
        ("<p>x <a title=\"a@b\">t</a></p>", "x [t]{title=\"a b\"}\n"),
        (
            "<p>x <a href=\"/o\" rel=\"a@b\">t</a></p>",
            "x [t](/o){rel=\"a b\"}\n",
        ),
        (
            "<p>x <img src=\"/o\" alt=\"t\" data-q=\"a@b\"></p>",
            "x ![t](/o){data-q=\"a b\"}\n",
        ),
        (
            "<p><abbr title=\"a@b\">HT</abbr> x</p>",
            "[HT]{abbr=\"a b\"} x\n",
        ),
        (
            "<p><time datetime=\"a@b\">x</time></p>",
            "[x]{time=\"a b\"}\n",
        ),
        (
            "<pre title=\"a@b\"><code>x</code></pre>",
            "``` \"a b\"\nx\n```\n",
        ),
        ("<ul><li title=\"a@b\">x</li></ul>", "-{title=\"a b\"} x\n"),
        (
            "<table><tr><td title=\"a@b\">x</td></tr></table>",
            "|{title=\"a b\"} x |\n",
        ),
        (
            "<p style=\"color:red;@top:1px\">x</p>",
            "{style=\"color:red; top:1px\"}\nx\n",
        ),
    ] {
        for end in ["\n", "\r\n", "\r", "&#10;", "&#13;"] {
            let html = html.replace('@', end);
            assert_eq!(
                from_html(&html),
                (source.into(), vec![HINT.into()]),
                "{html:?}"
            );
        }
    }
}

#[test]
fn each_value_is_reported_once_and_only_where_it_is_kept() {
    let source = |html: &str| from_html(html).0;
    let hints = |html: &str| from_html(html).1.iter().filter(|c| *c == HINT).count();
    let two = "<p>x <span data-a=\"a\nb\" data-b=\"c\n\nd\">t</span></p>";
    assert_eq!(source(two), "x [t]{data-a=\"a b\" data-b=\"c  d\"}\n");
    assert_eq!(hints(two), 2);
    for (html, written) in [
        ("<h1 id=\"a\nb\" data-carve-generated-id>H</h1>", "= H\n"),
        ("<p class=\"a\nb\">x</p>", "{.a .b}\nx\n"),
        ("<p>x <img src=\"/o\" alt=\"a\nb\"></p>", "x ![a\nb](/o)\n"),
    ] {
        assert_eq!(from_html(html), (written.into(), vec![]), "{html:?}");
    }
    assert_eq!(
        hints(
            "<p><span class=\"comment-start\" data-comment-id=\"a\nb\">c</span>x\
             <span class=\"comment-end\" data-comment-id=\"a\nb\"></span></p>"
        ),
        0
    );
}

#[test]
fn a_value_is_reported_beside_a_ranged_comment() {
    let (source, codes) = from_html(
        "<p><span class=\"comment-start\" data-comment-id=\"1\">c</span>x\
         <span class=\"comment-end\" data-comment-id=\"1\"></span> \
         <span title=\"a\nb\"></span><img src=\"/o\" alt=\"t\" title=\"c\nd\"></p>",
    );
    assert!(source.contains("title=\"a b\""), "{source}");
    assert_eq!(codes.iter().filter(|c| *c == HINT).count(), 2, "{codes:?}");
    assert!(!codes.iter().any(|c| c == "field-unspellable"), "{codes:?}");
}

#[test]
fn a_line_break_in_a_markdown_title_is_a_space() {
    for (input, source) in [
        ("x [t](/o \"a@b\")", "x [t](/o \"a b\")\n"),
        ("x ![t](/o \"a@b\")", "x ![t](/o \"a b\")\n"),
        ("[t](/o (a@b))", "[t](/o \"a b\")\n"),
        ("> [t](/o \"a@> b\")", "> [t](/o \"a b\")\n"),
        ("- [t](/o \"a@  b\")", "- [t](/o \"a b\")\n"),
        ("[l]: /u \"a@b\"\n\n[l]", "[l](/u \"a b\")\n"),
        ("x [t](/o \"a&#10;b\")", "x [t](/o \"a b\")\n"),
    ] {
        for format in [ImportFormat::Markdown, ImportFormat::Gfm] {
            for end in ["\n", "\r\n", "\r"] {
                let input = input.replace('@', end);
                let result = Carve::new()
                    .import_from(
                        &input,
                        format,
                        &ImportOptions::default(),
                        &LossOptions::default(),
                    )
                    .expect("import");
                let codes: Vec<&str> = result
                    .diagnostics
                    .iter()
                    .map(|d| d.code.as_str())
                    .filter(|c| !c.starts_with("markdown-"))
                    .collect();
                assert_eq!(result.source, source, "{input:?}");
                assert_eq!(codes, [HINT], "{input:?}");
            }
        }
    }
}

#[test]
fn a_djot_destination_wraps_at_any_line_end() {
    for (input, source) in [
        ("[t](/o@b)", "[t](/ob)\n"),
        ("![t](/o@b)", "![t](/ob)\n"),
        ("> [t](/o@> b)", "> [t](/ob)\n"),
        ("- [t](/o@  b)", "- [t](/ob)\n"),
        ("[t][a@b]@@[a b]: /u", "[t](/u)\n"),
    ] {
        for end in ["\n", "\r\n", "\r"] {
            let result = Carve::new()
                .import_from(
                    &input.replace('@', end),
                    ImportFormat::Djot,
                    &ImportOptions::default(),
                    &LossOptions::default(),
                )
                .expect("import");
            assert_eq!(result.source, source, "{input:?} {end:?}");
        }
    }
}
