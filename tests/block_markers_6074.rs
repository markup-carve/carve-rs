//! A marker is recognized only when the complete opener has the required parts.
use carve::options::RenderOptions;

#[test]
fn snippet_gap_requires_an_attribute_part() {
    for source in ["{$v }: x", "{$v    }: x", "{$v }{.k}: x"] {
        assert_eq!(
            carve::render(source, &RenderOptions::default()),
            format!("<p>{source}</p>")
        );
    }
    for source in ["{$v}: x", "{$v .k }: x"] {
        assert_eq!(carve::render(source, &RenderOptions::default()), "");
    }
}
