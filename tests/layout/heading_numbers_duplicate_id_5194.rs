//! carve-rs#5194: a cross-reference to a duplicate authored id names the first numbered heading (C2-H-024).
use carve::api::{Carve, RenderOptions, extensions};

fn html(source: &str) -> String {
    let mut host = Carve::new();
    host.register(extensions::heading_numbers(
        extensions::HeadingNumbersOptions::default(),
    ))
    .unwrap();
    host.render(source, &RenderOptions::default()).unwrap()
}

#[test]
fn the_first_heading_labels_the_reference() {
    assert_eq!(
        html("{#dup}\n# First\n\n{#dup}\n# Second\n\nSee </#dup>.\n"),
        "<section id=\"dup\">\n  <h1><span class=\"section-number\">1</span> First</h1>\n</section>\n<section id=\"dup\">\n  <h1><span class=\"section-number\">2</span> Second</h1>\n  <p>See <a href=\"#dup\">Section 1 - First</a>.</p>\n</section>"
    );
}

#[test]
fn an_unnumbered_first_heading_leaves_the_numbered_one() {
    let out = html("{#dup .unnumbered}\n# First\n\n{#dup}\n# Second\n\nSee </#dup>.\n");
    assert!(
        out.contains("<a href=\"#dup\">Section 1 - Second</a>"),
        "{out}"
    );
}
