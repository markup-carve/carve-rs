//! Raw HTML off escapes authored raw content, not the heading markup a
//! render-stage extension injects (markup-carve/carve-rs#5292).

use carve::{HeadingNumbers, HeadingPermalinks, Options};

const SOURCE: &str = "# Hello\n\n<b>raw</b>\n";

#[test]
fn permalink_and_number_markup_stays_markup_with_raw_html_off() {
    let permalinks = HeadingPermalinks::new();
    let numbers = HeadingNumbers::new();
    let opts = Options::new()
        .with_extension(&permalinks)
        .with_extension(&numbers)
        .with_raw_html(false);
    // carveToHtml(SOURCE, {extensions:[headingPermalinks(), headingNumbers()], allowRawHtml:false}), carve-js 0.1.17
    assert_eq!(
        carve::to_html_with_options(SOURCE, &opts),
        "<section id=\"Hello\">\n  <h1><span class=\"section-number\">1</span> Hello <a href=\"#Hello\" class=\"permalink\" aria-label=\"Permalink\">¶</a></h1>\n  <p>&lt;b&gt;raw&lt;/b&gt;</p>\n</section>"
    );
}

#[test]
fn authored_raw_inline_in_a_heading_is_still_escaped() {
    let permalinks = HeadingPermalinks::new();
    let opts = Options::new()
        .with_extension(&permalinks)
        .with_raw_html(false);
    let html = carve::to_html_with_options("# A <b>bold</b> title\n", &opts);
    assert!(html.contains("A &lt;b&gt;bold&lt;/b&gt; title"), "{html}");
    assert!(html.contains("<a href=\"#"), "{html}");
}
