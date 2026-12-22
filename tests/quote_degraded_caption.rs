//! C2-H-006 with C2-H-165: a quote whose only visible child degrades to one paragraph takes the one-line form.
use carve::api::json::call;

fn html(source: &str) -> String {
    let request =
        serde_json::json!({"call": "render", "source": source, "options": {"profile": "comment"}});
    call(&request.to_string())
}

#[test]
fn a_caption_alone_is_the_one_paragraph() {
    let out = html("> ```js\n> \n> ```\n> ^ Cap\n");
    assert!(out.contains("<blockquote><p>Cap</p></blockquote>"), "{out}");
}

#[test]
fn a_body_and_a_caption_are_two_paragraphs() {
    let out = html("> ```js\n> x\n> ```\n> ^ Cap\n");
    assert!(out.contains(r"<p>x</p>\n  <p>Cap</p>"), "{out}");
}
