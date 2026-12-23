//! C2-I-074 with C2-I-089: an image whose alt text holds a `%%` forms as it does with other text in
//! its place, also when an early pass reads a note in the alt text otherwise.
use carve::api::{ParseOptions, encode_tree, parse};
use serde_json::Value;

fn paragraph(source: &str) -> Value {
    let tree = parse(source, &ParseOptions::default()).unwrap();
    let tree: Value = serde_json::from_str(&encode_tree(&tree).to_string()).unwrap();
    tree["children"][0]["children"].clone()
}

#[test]
fn an_image_is_kept_over_a_note_that_settles_late() {
    for alt in ["^[ %%[^]]", " %%^[\n[^][^", " %%^[[^][^"] {
        for alt in [alt.to_string(), alt.replace("%%", "aa")] {
            let children = paragraph(&format!("![{alt}][]"));
            assert_eq!(children.as_array().unwrap().len(), 1, "{alt}");
            assert_eq!(children[0]["type"], "image", "{alt}");
            assert_eq!(children[0]["alt"], alt.as_str());
        }
    }
}

#[test]
fn a_comment_in_a_label_of_the_alt_text_brings_no_image_back() {
    // With other text in its place the label takes the `]` that would close the image.
    let children = paragraph("![ %%^[\n[^ %%][^][]");
    assert!(
        children
            .as_array()
            .unwrap()
            .iter()
            .all(|node| node["type"] != "image"),
        "{children}"
    );
}
