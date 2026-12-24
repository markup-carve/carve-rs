//! carve#8656 point 3: repeated indexes share one output budget, and the
//! attributes of a term count toward it as they are written.
use carve::api::extensions::{self, IndexOptions};
use carve::api::{Carve, RenderOptions};

fn render(term: &str) -> String {
    let mut host = Carve::new();
    host.register(extensions::index(IndexOptions::default()))
        .unwrap();
    let source = format!(":index[{term}]\n{}", "\n::: index\n:::\n".repeat(200));
    host.render(&source, &RenderOptions::default()).unwrap()
}

#[test]
fn the_attributes_of_a_term_count_toward_the_budget() {
    let long = "v".repeat(12_000);
    for term in [":foo[a]", "[a]", "/a/"] {
        let html = render(&format!("{term}{{data-v={long}}}"));
        assert!(html.len() < 1_050_000, "{term}: {}", html.len());
        assert!(html.len() > 900_000, "{term}: {}", html.len());
    }
}

#[test]
fn an_attribute_counts_as_written_and_a_dropped_one_not_at_all() {
    let escaped = render(&format!("[a]{{data-v=\"{}\"}}", "&".repeat(12_000)));
    assert!(escaped.len() < 1_100_000, "{}", escaped.len());
    let dropped = render(&format!("[a]{{data-marker={}}}", "v".repeat(12_000)));
    assert_eq!(dropped.matches("class=\"index-backref\"").count(), 200);
}
