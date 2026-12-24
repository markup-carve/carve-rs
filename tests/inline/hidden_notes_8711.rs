//! C2-I-089: a note reads the same behind any number of notes that a code span leaves open
//! (carve#8711). The code span hides each `^[` from the pass in which every caret pair opens.

const FRONT: &str = "^[[^`]]`\n";
const LAST: &str = "^[a ^[b]]`\n";

fn render(source: &str) -> String {
    carve::render(source, &carve::RenderOptions::default())
}

#[test]
fn only_the_last_line_is_a_note() {
    for count in [1, 7, 8, 40, 198] {
        let html = render(&(FRONT.repeat(count) + LAST));
        let front = "^[[^<code>]]</code>\n".repeat(count);
        assert!(
            html.starts_with(&format!("<p>{front}<a id=\"fnref1\"")),
            "{count} in front: {html}"
        );
        assert_eq!(
            html.matches("role=\"doc-noteref\"").count(),
            1,
            "{count} in front"
        );
        assert!(
            html.contains("<p>a ^[b]<a href=\"#fnref1\""),
            "{count} in front: {html}"
        );
    }
}

/// The read ahead of the hidden second note meets the notes behind it; the pass settles those in
/// source order, so the first note inside the second one still reads as a link.
#[test]
fn a_read_ahead_settles_no_note_behind_it() {
    let html = render("^[[^`]]`^[[^z](u)`^[^[x](])^[^[x](])[^]\n");
    assert!(html.contains("^[<a href=\"u\">^z</a>`"), "{html}");
}
