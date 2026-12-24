//! C2-I-074 with C2-I-024 and C2-I-089: a `%%` in an image over several lines is alt text in every
//! pass that settles the notes, also where only a later line shows the image (carve#8595).

fn assert_html(source: &str, html: &str) {
    let shown = carve::render(source, &carve::RenderOptions::default());
    assert_eq!(shown, html, "{source}");
}

#[test]
fn an_image_over_lines_behind_an_unclosed_note_is_kept() {
    for (source, html) in [
        (
            "^[![^[[^][^] %%]\n![[^] %%](u)",
            "<p>^[<img src=\"u\" alt=\"^[[^][^] %%]\n![[^] %%\"></p>",
        ),
        (
            "x^[![[^[^][^] %% a]\n![[^]^[ %%]](u)",
            "<p>x^[<img src=\"u\" alt=\"[^[^][^] %% a]\n![[^]^[ %%]\"></p>",
        ),
        (
            "x^[a![[^]^[ %%]\n![[^][^][^] %%](u)\n![[^b] %%]",
            "<p>x^[a<img src=\"u\" alt=\"[^]^[ %%]\n![[^][^][^] %%\">\n![[^b]</p>",
        ),
        (
            "x^[![[^b] %%\n^[![^[[^][^] %%](u)\n[![ %%\n![[^][^] %% ](u)](u)",
            "<p>x^[![[^b]\n^[<img src=\"u\" alt=\"^[[^][^] %%](u)\n[![ %%\n![[^][^] %% ](u)\"></p>",
        ),
        (
            "x^[[a![^[[^][^][^] %%]\na![a[^] %% ](u)]\n![[ %%](u)\n![[[^b] %%]]\na![[[^] %%]",
            "<p>x^[[a<img src=\"u\" alt=\"^[[^][^][^] %%]\na![a[^] %% \">]\n![[\n![[[^b]\na![[[^]</p>",
        ),
    ] {
        assert_html(source, html);
    }
}

#[test]
fn an_image_on_one_line_is_kept_beside_a_line_without_one() {
    assert_html(
        "x^[![[^] %%](u)\n![[^ %%]",
        "<p>x^[<img src=\"u\" alt=\"[^] %%\">\n![[^</p>",
    );
    assert_html(
        "x^[![^[ %%\n![a[^] %% ](u)",
        "<p>x^[![^[\n<img src=\"u\" alt=\"a[^] %% \"></p>",
    );
    assert_html(
        "x%%^[a\n![[^] %% ](u)a",
        "<p>x%%^[a\n<img src=\"u\" alt=\"[^] %% \">a</p>",
    );
}

/// With other text for the `%%` the second line holds the image, so the first `%%` is a comment,
/// and none forms.
#[test]
fn an_opener_whose_comment_shows_a_later_one_forms_no_image() {
    assert_html(
        "x^[[![^[[^][^] %%]\n![[^] %%](u)",
        "<p>x^[[![^[[^][^]\n![[^]</p>",
    );
}

/// The note passes run out before this many notes settle; the images in front of the open ones stay.
#[test]
fn more_notes_than_the_passes_settle_lose_no_image_in_front() {
    let source = "x ^[![^[[^][^] %%]\n![[^] %%](u)\n".repeat(1200);
    let shown = carve::render(&source, &carve::RenderOptions::default());
    let image = "x ^[<img src=\"u\" alt=\"^[[^][^] %%]\n![[^] %%\">\n".repeat(600);
    assert!(shown.starts_with(&format!("<p>{image}")));
}

#[test]
fn more_notes_than_the_passes_settle_lose_no_image_behind() {
    let notes = "x ^[![^[[^][^] aa]\n![[^] aa](u)\n".repeat(800);
    let source = format!("{notes}x ![ %% ](v)\nx ![ %% hidden");
    let shown = carve::render(&source, &carve::RenderOptions::default());
    assert!(shown.ends_with("x <img src=\"v\" alt=\" %% \">\nx ![</p>"));
}

/// carve-js#6789 and carve-js#6790, the first with the ruling on carve#8616.
#[test]
fn a_comment_refuses_no_opener_and_a_kept_percent_cuts_no_label() {
    assert_html(
        "![ %%]\n![ %%]](u)",
        "<p><img src=\"u\" alt=\" %%]\n![ %%]\"></p>",
    );
    assert_html(
        "^[![[^][^ %% ][^](v)](u)",
        "<p>^[<img src=\"u\" alt=\"[^][^ %% ][^](v)\"></p>",
    );
}

/// carve#8600: a label that one pass cut at a `%%` counts as misread once that `%%` is text.
#[test]
fn a_label_cut_in_an_earlier_pass_is_read_again() {
    for (source, html) in [
        (
            "^[![^[^][^][[^][^ %%]\n![[^] %%](u)",
            "<p>^[![^[^][^][[^][^\n<img src=\"u\" alt=\"[^] %%\"></p>",
        ),
        (
            "^[![[^][^ %% ][^](v)](u)",
            "<p>^[<img src=\"u\" alt=\"[^][^ %% ][^](v)\"></p>",
        ),
        (
            "^[![[^][![  %% a]](u)",
            "<p>^[<img src=\"u\" alt=\"[^][![  %% a]\"></p>",
        ),
        (
            "^[![[^][![ %%](v)](u)",
            "<p>^[<img src=\"u\" alt=\"[^][![ %%](v)\"></p>",
        ),
    ] {
        assert_html(source, html);
    }
}
