use carve::api::{Carve, ParseOptions, RenderOptions, extensions};

#[test]
fn removed_details_renders_elements_in_diff() {
    let mut carve = Carve::new();
    carve
        .register(extensions::details(extensions::DetailsOptions::default()))
        .expect("details registers");
    let before = carve
        .parse(
            "::: details \"More\"\nBody.\n:::\n",
            &ParseOptions::default(),
        )
        .expect("old document parses");
    let after = carve
        .parse("", &ParseOptions::default())
        .expect("empty document parses");
    assert_eq!(
        carve
            .render_diff(&before, &after, &RenderOptions::default())
            .expect("diff renders"),
        "<del class=\"carve-diff\">\n  <details>\n    <summary>More</summary>\n    <p>Body.</p>\n  </details>\n</del>"
    );
}
