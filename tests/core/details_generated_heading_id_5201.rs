//! carve-rs#5201: a heading inside a disclosure keeps the document-wide generated id (C2-H-024, C2-A-134).
use carve::api::{Carve, RenderOptions, extensions};

fn html(source: &str) -> String {
    let mut host = Carve::new();
    host.register(extensions::details(extensions::DetailsOptions::default()))
        .unwrap();
    host.render(source, &RenderOptions::default()).unwrap()
}

#[test]
fn the_inner_heading_takes_the_next_id() {
    assert_eq!(
        html("# H\n\n::: details \"T\"\n# H\n\nx\n:::\n"),
        "<section id=\"H\">\n  <h1>H</h1>\n  <details>\n    <summary>T</summary>\n    <h1 id=\"H-2\">H</h1>\n    <p>x</p>\n  </details>\n</section>"
    );
}

#[test]
fn sibling_disclosures_keep_distinct_ids() {
    let out = html("# H\n\n::: details \"T\"\n# H\n:::\n\n::: details \"U\"\n# H\n:::\n");
    assert!(out.contains("<h1 id=\"H-2\">H</h1>"), "{out}");
    assert!(out.contains("<h1 id=\"H-3\">H</h1>"), "{out}");
}

#[test]
fn a_later_top_level_heading_counts_the_inner_one() {
    let out = html("# H\n\n::: details \"T\"\n# H\n:::\n\n# H\n");
    assert!(out.contains("<h1 id=\"H-2\">H</h1>"), "{out}");
    assert!(out.contains("<section id=\"H-3\">"), "{out}");
}
