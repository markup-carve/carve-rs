//! C2-I-024 with C2-I-074: the leftmost `%%` that stands in no image once each is read as text is a
//! comment, and the content is read again. No opener is refused, so a later `%%` may still stand in
//! an image that an earlier one is in too (carve#8616).

fn assert_html(source: &str, html: &str) {
    let shown = carve::render(source, &carve::RenderOptions::default());
    assert_eq!(shown, format!("<p>{html}</p>"), "{source}");
}

#[test]
fn an_opener_forms_its_image_behind_a_comment() {
    for alt in [
        " %% ^[\n![ %% ^[\n]\n]\n",
        "a %% ]\n![b %% ]\n",
        "a %% ]\n![b %% ]\n![c %% ]\n",
        "a %% ]\n[b\n] ![c](v) %% d\n",
        " %% ^[\n![ %% ^[\n](u)\n]\n",
    ] {
        assert_html(
            &format!("![{alt}](u)"),
            &format!("<img src=\"u\" alt=\"{alt}\">"),
        );
        assert_html(
            &format!("*x* [a![{alt}](u)"),
            &format!("<strong>x</strong> [a<img src=\"u\" alt=\"{alt}\">"),
        );
    }
}

#[test]
fn a_label_is_read_by_the_same_rule() {
    for (source, html) in [
        // The label of a full reference takes both, so the `%%` stands in no image.
        ("[x][![ %%](v)", "[x][!["),
        (
            "x^[[![[^![ %%](u)\n[! %](u)",
            "x^[[![[^![\n<a href=\"u\">! %</a>",
        ),
        // The label of the image itself is cut first, and that comment stays.
        ("![ %%][\n![ %%]](u)", "![\n!["),
        // The first comment changes the label in front of the second.
        (
            "^[![[^][^ %%\n%%][^](v)][^](u)",
            "^[<img src=\"v\" alt=\"[^][^ %%\n%%][^\">][^](u)",
        ),
        // Only an earlier pass over the notes keeps the `%%`.
        ("^[[![ %%[^](u)[[^]][![ %%](v)]", "^[[!["),
        (
            "^[![[^][![ %%](v)](u)",
            "^[<img src=\"u\" alt=\"[^][![ %%](v)\">",
        ),
    ] {
        assert_html(source, html);
    }
}

/// The first comment leaves an image open, so the second `%%` is text and its `{%` takes the
/// brackets of the third line.
#[test]
fn a_comment_that_a_later_read_shows_as_text_is_read_again() {
    assert_html(
        "x ![ %% ]\ny %% {%\nz ![[%} %% ](u)",
        "x <img src=\"u\" alt=\" %% ]\ny %% {%\nz ![[%} %% \">",
    );
}
