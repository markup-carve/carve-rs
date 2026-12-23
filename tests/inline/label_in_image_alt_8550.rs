//! C2-I-074 with C2-I-077: the alt text of an image is source, so a `%%` cuts no label in it
//! (carve#8550).
use carve::lint::{LintOptions, lint};

fn html(source: &str) -> String {
    carve::render(source, &carve::RenderOptions::default())
}

fn lint_codes(source: &str) -> Vec<String> {
    let findings = lint(source, &LintOptions::default());
    findings.iter().map(|finding| finding.code.to_string()).collect()
}

#[test]
fn a_comment_marker_in_a_label_of_the_alt_text_keeps_the_image() {
    for alt in ["a [^ %% b] c", "a [x][k[ %% ] c", "a [x][k %% b] c", "a ![x][k[ %% ] c"] {
        let image = format!("<img src=\"u\" alt=\"{alt}\">");
        assert_eq!(html(&format!("![{alt}](u)")), image);
        assert_eq!(html(&format!("x ![{alt}](u)")), format!("<p>x {image}</p>"));
        assert_eq!(lint_codes(&format!("![{alt}](u)")), [""; 0], "{alt}");
    }
}

#[test]
fn an_undefined_image_reference_shows_its_source() {
    let source = "![^[ %[^ %%]]][]";
    assert_eq!(html(source), format!("<p>{source}</p>"));
    assert_eq!(lint_codes(source), ["unresolved-reference-link"]);
}

#[test]
fn a_label_takes_the_bracket_that_would_close_the_image() {
    assert_eq!(html("![a [^ %% ](u)"), "<p>![a [^</p>");
}

#[test]
fn a_comment_cuts_the_own_label_of_the_image() {
    assert_eq!(html("![a][b %% c]"), "<p>![a][b</p>");
}

#[test]
fn an_opener_in_front_that_forms_no_image_changes_nothing() {
    let image = "<img src=\"u\" alt=\" %% \">";
    assert_eq!(html("x [^![ %% ](u)"), format!("<p>x [^{image}</p>"));
    assert_eq!(html("![a [^![ %% ](u)"), format!("<p>![a [^{image}</p>"));
    // More openers than passes: the comment still starts where no image forms.
    let openers = "![a [^".repeat(20);
    assert_eq!(html(&format!("{openers} %% b")), format!("<p>{openers}</p>"));
}
