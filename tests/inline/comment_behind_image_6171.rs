//! C2-I-024, C2-I-074, C2-I-089: a line comment behind a `![` that forms no image leaves the lines
//! below it as they read behind text.
use carve::api::{Carve, RenderOptions};

fn html(source: &str) -> String {
    Carve::new()
        .render(source, &RenderOptions::default())
        .unwrap()
}

#[test]
fn a_comment_behind_an_open_image_leaves_the_next_line_alone() {
    // Read as alt text, the first comment opens a code span that hides the `^[` below it.
    assert_eq!(html("![ %%`\n^[`![[][^ %%][]^[\n"), "<p>![\n^[`![[][^</p>");
    // Read as alt text, the first comment ends no note.
    assert_eq!(
        html("![^[ %%]\n[[][^[ x%]]]\n"),
        "<p>![^[\n[[][^[ x%]]]</p>"
    );
    assert_eq!(html("[^[ %%]\n[[][^[ x%]]]\n"), "<p>[^[\n[[][^[ x%]]]</p>");
}

#[test]
fn a_footnote_reference_below_such_a_comment_resolves() {
    for (first, text) in [("![^[[ %%``]`", "![^[["), ("x", "x")] {
        let html = html(&format!("{first}\n[^ x%`]\n\n[^x%`]: note\n"));
        assert!(html.starts_with(&format!("<p>{text}\n<a ")), "{html}");
    }
}
