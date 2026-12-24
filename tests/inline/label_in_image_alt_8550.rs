//! C2-I-074 with C2-I-077: the alt text of an image is source, so a `%%` cuts no label in it
//! (carve#8550).
use carve::lint::{LintOptions, lint};

fn html(source: &str) -> String {
    carve::render(source, &carve::RenderOptions::default())
}

fn lint_codes(source: &str) -> Vec<String> {
    let findings = lint(source, &LintOptions::default());
    findings
        .iter()
        .map(|finding| finding.code.to_string())
        .collect()
}

#[test]
fn a_comment_marker_in_a_label_of_the_alt_text_keeps_the_image() {
    for alt in [
        "a [^ %% b] c",
        "a [x][k[ %% ] c",
        "a [x][k %% b] c",
        "a ![x][k[ %% ] c",
    ] {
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
fn a_label_in_front_takes_the_percent_signs() {
    // With other text for the `%%` the label is a footnote reference and no image forms (carve#8616).
    assert_eq!(html("x [^![ %% ](u)"), "<p>x [^![</p>");
    assert_eq!(html("![a [^![ %% ](u)"), "<p>![a [^![</p>");
    // More openers than passes: the comment still starts where no image forms.
    let openers = "![a [^".repeat(20);
    assert_eq!(
        html(&format!("{openers} %% b")),
        format!("<p>{openers}</p>")
    );
}

#[test]
fn a_note_does_not_rest_on_an_image_that_does_not_form() {
    // The label is cut, so the note would close only with it open (C2-I-089).
    let link = "^[<a href=\"u\">^b\n</a></p>";
    assert_eq!(html("x a ^[[^b %%\n](u)"), format!("<p>x a {link}"));
    assert_eq!(html("x ![a ^[[^b %%\n](u)"), format!("<p>x ![a {link}"));
}

#[test]
fn a_comment_behind_openers_whose_label_takes_the_last_one() {
    for count in [1, 6, 20] {
        let openers = "![a [^".repeat(count);
        assert_eq!(
            html(&format!("x {openers}![ %% ](u)")),
            format!("<p>x {openers}![</p>")
        );
    }
}

#[test]
fn a_note_in_a_comment_before_loses_no_image() {
    let image = "<img src=\"u\" alt=\"[^[] %% \">";
    assert_eq!(
        html("x ![ %% ^[\ny ![[^[] %% ](u)]"),
        format!("<p>x ![\ny {image}]</p>")
    );
}

#[test]
fn an_image_opener_at_the_depth_cap_loses_no_other_image() {
    let capped = format!(" {}![", "[".repeat(200));
    let image = "<img src=\"u\" alt=\"^[ %%[^]]\">";
    assert_eq!(
        html(&format!("x ![^[ %%[^]]](u){capped}")),
        format!("<p>x {image}{capped}</p>")
    );
}

#[test]
fn comments_that_hide_the_next_opener_stay_comments() {
    // More of them than passes: each speculative `{%` hides the next `![`.
    let lines = "x ![ %% hidden {%\n".repeat(9);
    let shown = "x ![\n".repeat(9);
    assert_eq!(
        html(&format!("{lines}end %}}")),
        format!("<p>{shown}end %}}</p>")
    );
}

#[test]
fn many_comments_before_lose_no_image() {
    let image = "<img src=\"u\" alt=\"[^[] %% \">";
    for count in [4, 20] {
        let lines = "x ![ %% hi\n".repeat(count);
        let shown = "x ![\n".repeat(count);
        assert_eq!(
            html(&format!("{lines}x ![ %% ^[\ny ![[^[] %% ](u)]")),
            format!("<p>{shown}x ![\ny {image}]</p>")
        );
    }
}

#[test]
fn an_image_opener_at_the_depth_cap_makes_no_image() {
    let capped = format!(" {}![", "[".repeat(200));
    assert_eq!(
        html(&format!("x ![a ^[[^b %%\n](u){capped}")),
        format!("<p>x ![a ^[<a href=\"u\">^b\n</a>{capped}</p>")
    );
}

#[test]
fn an_image_that_a_later_note_pass_shows_is_kept() {
    let shown = html("x ^[[^`]`]]![^[ %%[^]]](u)`z`");
    assert!(shown.contains("alt=\"^[ %%[^]]\""), "{shown}");
}

#[test]
fn a_refused_image_keeps_no_comment_of_a_nested_opener() {
    assert_eq!(html("x ![[^![[^ %% ]]](u)"), "<p>x ![[^![[^</p>");
}

#[test]
fn many_comments_behind_lose_no_image() {
    let lines = "\nx ![ %% hi".repeat(20);
    let shown = "\nx ![".repeat(20);
    let image = "<img src=\"u\" alt=\"a [^ %% b] c\">";
    assert_eq!(
        html(&format!("x ![a [^ %% b] c](u){lines}")),
        format!("<p>x {image}{shown}</p>")
    );
}

#[test]
fn brackets_up_to_the_depth_cap_lose_no_later_image() {
    let shown = html(&format!(
        "x ![a [^ %% b] {}\ny ![[a] %% ](u)",
        "[".repeat(198)
    ));
    assert!(shown.contains("alt=\"[a] %% \""), "{shown}");
}
