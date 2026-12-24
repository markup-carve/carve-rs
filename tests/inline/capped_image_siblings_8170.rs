use carve::api::{self, ParseOptions, RenderOptions};

fn html(source: &str) -> String {
    let tree = api::parse(source, &ParseOptions::default()).expect("valid sibling source");
    api::render_tree(&tree, &RenderOptions::default()).expect("render sibling source")
}

#[test]
fn a_note_in_front_of_a_capped_image_takes_the_last_free_entry() {
    let source = include_str!("capped_image_sibling_390.crv");
    let rendered = html(source);
    assert_eq!(
        rendered.matches("role=\"doc-noteref\"").count(),
        2,
        "{rendered}"
    );
}

#[test]
fn a_capped_image_does_not_lose_the_later_sibling_note() {
    let source = include_str!("capped_image_sibling_371.crv");
    let rendered = html(source);
    assert_eq!(
        rendered.matches("role=\"doc-noteref\"").count(),
        2,
        "{rendered}"
    );
}

#[derive(serde::Deserialize)]
struct SiblingCase {
    id: usize,
    source: String,
    expected: String,
}

#[test]
fn all_ticket_sibling_readings_match_the_reference() {
    let cases: Vec<SiblingCase> =
        serde_json::from_str(include_str!("capped_image_siblings_8170.json"))
            .expect("valid sibling fixture");
    assert_eq!(cases.len(), 14);
    for case in cases {
        assert_eq!(html(&case.source), case.expected, "variant {}", case.id);
    }
}
