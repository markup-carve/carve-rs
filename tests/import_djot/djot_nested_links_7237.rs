//! carve#7237: Djot import keeps an outer link around a nested one
//! (C2-I-071, C2-A-111; carve-js#6043).

use carve::api::{self, RenderOptions, json::call};
use serde_json::{Value, json};

fn djot(source: &str) -> Value {
    let response: Value = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": "djot", "source": source}).to_string(),
    ))
    .unwrap();
    response["ok"].clone()
}

fn source(input: &str) -> String {
    djot(input)["source"].as_str().unwrap().to_string()
}

fn render(source: &str) -> String {
    api::render(source, &RenderOptions::default()).unwrap()
}

#[test]
fn keeps_the_outer_reference_around_an_unresolved_inner_reference() {
    let input = "[[a][] y][k]\n\n[k]: outer\n";
    assert_eq!(source(input), input);
    assert_eq!(render(input), "<p><a href=\"outer\">[a][] y</a></p>");
}

#[test]
fn keeps_both_resolved_links_inside_a_referenced_outer_link() {
    let result = djot("[a [b](u\nv) c][]\n\n[a b c]: x\n");
    assert_eq!(result["source"], "[a [b](uv) c](x)\n");
    assert_eq!(result["diagnostics"], json!([]));
}

#[test]
fn uses_a_full_outer_reference_where_the_text_names_another_key() {
    let input = "[[a][missing] y][]\n\n[a y]: outer\n";
    assert_eq!(source(input), "[[a][missing] y][a y]\n\n[a y]: outer\n");
}

#[test]
fn keeps_the_outer_destination_in_its_family() {
    for (input, expected) in [
        ("[[a][] y](outer)", "[[a][] y](outer)\n"),
        (
            "- [[a][] y][k]\n\n[k]: outer",
            "- [[a][] y][k]\n\n[k]: outer\n",
        ),
        (
            "> [[a][] y][k]\n\n[k]: outer",
            "> [[a][] y][k]\n\n[k]: outer\n",
        ),
        (
            "[[a][] y][k] and [z](u)\n\n[k]: outer",
            "[[a][] y][k] and [z](u)\n\n[k]: outer\n",
        ),
    ] {
        let written = source(input);
        assert_eq!(written, expected, "{input:?}");
        assert!(render(&written).contains("<a href=\"outer\">[a][] y</a>"));
    }
}

#[test]
fn leaves_an_autolink_inside_a_link_to_the_html_parser() {
    assert_eq!(
        source("[<http://x.y> y][k]\n\n[k]: outer\n"),
        // carve#7316: the emptied outer link keeps its destination.
        "[](outer)[http://x.y](http://x.y) y\n"
    );
}

#[test]
fn prose_that_spells_the_marker_keeps_nested_links() {
    let input = "data-carve-djot-nested-link\n\n[[a][] y][k]\n\n[k]: outer\n";
    assert_eq!(source(input), input);
}
