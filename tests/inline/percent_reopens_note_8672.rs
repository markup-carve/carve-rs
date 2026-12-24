//! C2-I-074: a `%%` on a later line waits for the next read where the comment on the first line
//! reopens a note or a label in front of it (carve#8672).

fn render(source: &str) -> String {
    carve::render(source, &carve::RenderOptions::default())
}

#[test]
fn a_comment_that_takes_the_closer_of_a_note() {
    let html = render("![^[ %% ]\n![[^x][[ %% ]](u)]\n");
    assert!(
        html.starts_with(
            "<p>![<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a></p>"
        ),
        "{html}"
    );
    assert!(
        html.contains("<p><img src=\"u\" alt=\"[^x][[ %% ]\"><a href=\"#fnref1\""),
        "{html}"
    );
}

#[test]
fn a_note_opener_behind_a_comment_ends_the_run() {
    assert_eq!(
        render("![a %% ]\nx %% [^\n![b %% [[]](u)\n"),
        "<p><img src=\"u\" alt=\"a %% ]\nx %% [^\n![b %% [[]\"></p>"
    );
}

#[test]
fn a_label_cut_at_a_percent_ends_the_run() {
    assert_eq!(
        render("![a %% ]\nx [k][ %%\n[]![b %% ]](u)\n"),
        "<p><img src=\"u\" alt=\"a %% ]\nx [k][ %%\n[]![b %% ]\"></p>"
    );
}
