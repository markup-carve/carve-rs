//! carve-rs#5533: C2-H-141 merges the definition's `lang` into an image, and an
//! overridden key follows the definition's other keys, as for a link.

use carve::options::RenderOptions;

fn html(src: &str) -> String {
    carve::render(src, &RenderOptions::default())
}

#[test]
fn c2_h_141_an_image_takes_the_language_of_its_definition() {
    assert_eq!(
        html("![a]\n\n{:de}\n[a]: /i.png\n"),
        "<p><img src=\"/i.png\" alt=\"a\" lang=\"de\"></p>"
    );
    assert_eq!(
        html("{.p :fr}\n![a]\n\n{:de}\n[a]: /i.png\n"),
        "<p class=\"p\" lang=\"fr\"><img src=\"/i.png\" alt=\"a\" lang=\"de\"></p>"
    );
}

#[test]
fn c2_h_141_an_overridden_key_follows_the_definition_keys() {
    assert_eq!(
        html("![a][]{k=2}\n\n{k=1 m=1}\n[a]: /i.png\n"),
        "<img src=\"/i.png\" alt=\"a\" m=\"1\" k=\"2\">"
    );
    assert_eq!(
        html("{k=1 q=3}\n![a][]{k=2 m=1}\n\n{k=0 q=1 z=1}\n[a]: /i.png\n"),
        "<img src=\"/i.png\" alt=\"a\" z=\"1\" q=\"3\" k=\"2\" m=\"1\">"
    );
}
