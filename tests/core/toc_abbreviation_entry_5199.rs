//! carve-rs#5199: an extension slot renders the resolved view it was built from (C2-X-053),
//! so a TOC entry keeps a heading's abbreviation (C2-H-098).
use carve::api::{Carve, RenderOptions, extensions};

#[test]
fn the_toc_entry_keeps_the_abbreviation() {
    let mut host = Carve::new();
    host.register(extensions::table_of_contents(
        extensions::TableOfContentsOptions::default(),
    ))
    .unwrap();
    let out = host
        .render(
            "*[HTML]: HyperText Markup Language\n\n# The HTML h\n",
            &RenderOptions::default(),
        )
        .unwrap();
    assert_eq!(
        out,
        "<nav class=\"toc\" aria-label=\"Table of contents\">\n  <ul>\n    <li><a href=\"#The-HTML-h\">The <abbr title=\"HyperText Markup Language\">HTML</abbr> h</a></li>\n  </ul>\n</nav>\n<section id=\"The-HTML-h\">\n  <h1>The <abbr title=\"HyperText Markup Language\">HTML</abbr> h</h1>\n</section>"
    );
}
