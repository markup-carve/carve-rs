//! Complete Markdown import source and HTML pins for preserved form-feed assertions.
use carve::api::{self, Carve, MarkdownImportOptions, RenderOptions};

fn check(markdown: &str, expected_html: &str) -> String {
    let imported = Carve::new()
        .import_document(markdown, MarkdownImportOptions::default())
        .expect("import");
    assert_eq!(
        api::render(&imported.source, &RenderOptions::default()).expect("render"),
        expected_html
    );
    assert_eq!(
        api::render_tree(&imported.tree, &RenderOptions::default()).expect("render tree"),
        expected_html
    );
    imported.source
}

// form_feed_before_a_soft_break: complete direct and tree HTML for this Markdown input.
#[test]
fn compat01_formfeed_0() {
    let source = check("a\u{c}\nb\n", "<p>a\u{c}\nb</p>");
    assert_eq!(source, "a\u{c}\nb\n");
}

// vertical_tab_before_a_soft_break: complete direct and tree HTML for this Markdown input.
#[test]
fn compat01_formfeed_1() {
    let source = check("a\u{b}\nb\n", "<p>a�\nb</p>");
    assert_eq!(source, "a\u{b}\nb\n");
}

// form_feed_ending_the_document: complete direct and tree HTML for this Markdown input.
#[test]
fn compat01_formfeed_2() {
    let source = check("a\u{c}", "<p>a\u{c}</p>");
    assert_eq!(source, "a\u{c}\n");
}

// form_feed_with_crlf: complete direct and tree HTML for this Markdown input.
#[test]
fn compat01_formfeed_3() {
    let source = check("a\u{c}\r\nb\r\n", "<p>a\u{c}\nb</p>");
    assert_eq!(source, "a\u{c}\nb\n");
}

// two_form_feeds: complete direct and tree HTML for this Markdown input.
#[test]
fn compat01_formfeed_4() {
    let source = check("a\u{c}\u{c}\nb\n", "<p>a\u{c}\u{c}\nb</p>");
    assert_eq!(source, "a\u{c}\u{c}\nb\n");
}

// space_before_a_form_feed_is_interior: complete direct and tree HTML for this Markdown input.
#[test]
fn compat01_formfeed_5() {
    let source = check("a \u{c}\nb\n", "<p>a \u{c}\nb</p>");
    assert_eq!(source, "a \u{c}\nb\n");
}

// tab_before_a_form_feed_is_interior: complete direct and tree HTML for this Markdown input.
#[test]
fn compat01_formfeed_6() {
    let source = check("a\t\u{c}\nb\n", "<p>a\t\u{c}\nb</p>");
    assert_eq!(source, "a\t\u{c}\nb\n");
}

// one_space_after_a_form_feed_is_no_hard_break: complete direct and tree HTML for this Markdown input.
#[test]
fn compat01_formfeed_7() {
    let source = check("a\u{c} \nb\n", "<p>a\u{c}\nb</p>");
    assert_eq!(source, "a\u{c}\nb\n");
}

// two_spaces_after_a_form_feed_are_a_hard_break: complete direct and tree HTML for this Markdown input.
#[test]
fn compat01_formfeed_8() {
    let source = check("a\u{c}  \nb\n", "<p>a\u{c}<br>\nb</p>");
    assert_eq!(source, "a\u{c}\\\nb\n");
}

// setext_heading: complete direct and tree HTML for this Markdown input.
#[test]
fn compat01_formfeed_9() {
    let source = check(
        "a\u{c}\n===\n",
        "<section id=\"a\">\n  <h1>a\u{c}</h1>\n</section>",
    );
}

// block_quote: complete direct and tree HTML for this Markdown input.
#[test]
fn compat01_formfeed_10() {
    let source = check(
        "> a\u{c}\n> b\u{c}\n",
        "<blockquote><p>a\u{c}\nb\u{c}</p></blockquote>",
    );
    assert_eq!(source, "> a\u{c}\n> b\u{c}\n");
}

// tight_list: complete direct and tree HTML for this Markdown input.
#[test]
fn compat01_formfeed_11() {
    let source = check(
        "- a\u{c}\n- b\u{c}\n",
        "<ul>\n  <li>a\u{c}</li>\n  <li>b\u{c}</li>\n</ul>",
    );
    assert_eq!(source, "- a\u{c}\n- b\u{c}\n");
}

// after_emphasis: complete direct and tree HTML for this Markdown input.
#[test]
fn compat01_formfeed_12() {
    let source = check("*a*\u{c}\nb\n", "<p><em>a</em>\u{c}\nb</p>");
    assert_eq!(source, "/a/\u{c}\nb\n");
}

// after_code: complete direct and tree HTML for this Markdown input.
#[test]
fn compat01_formfeed_13() {
    let source = check("`c`\u{c}\nb\n", "<p><code>c</code>\u{c}\nb</p>");
    assert_eq!(source, "`c`\u{c}\nb\n");
}

// after_a_link: complete direct and tree HTML for this Markdown input.
#[test]
fn compat01_formfeed_14() {
    let source = check("[l](/u)\u{c}\nb\n", "<p><a href=\"/u\">l</a>\u{c}\nb</p>");
    assert_eq!(source, "[l](/u)\u{c}\nb\n");
}

// no_break_space_was_already_kept: complete direct and tree HTML for this Markdown input.
#[test]
fn compat01_formfeed_15() {
    let source = check("a \nb\n", "<p>a&nbsp;\nb</p>");
    assert_eq!(source, "a \nb\n");
}
