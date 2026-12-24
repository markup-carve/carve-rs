//! C2-I-074: how a `%%` behind an image opener reads does not depend on the number of lines in
//! front of it (carve#8652, carve#8681, carve#8707).

const FRONT: &str = "x ![ %% ]\ny ]\n";
const FRONT_HTML: &str = "x ![\ny ]\n";
const OVER_COMMENT: (&str, &str) = (
    "x ![a %% [\ny %% ](u)",
    "x <img src=\"u\" alt=\"a %% [\ny %% \">",
);
const OVER_OPENER: (&str, &str) = (
    "x ![a %% ]\ny ![b %% ]\n](u)",
    "x <img src=\"u\" alt=\"a %% ]\ny ![b %% ]\n\">",
);

fn render(source: &str) -> String {
    carve::render(source, &carve::RenderOptions::default())
}

/// `pair` many times between `front` and the image of `tail`.
fn check(front: &str, (pair, pair_html): (&str, &str), counts: &[usize], tail: (&str, &str)) {
    for &count in counts {
        let source = format!("{front}{}{}", pair.repeat(count), tail.0);
        let html = format!("<p>{front}{}{}</p>", pair_html.repeat(count), tail.1);
        assert!(
            render(&source) == html,
            "{count} of {pair:?} behind {front:?}"
        );
    }
}

#[test]
fn an_image_behind_any_number_of_comment_lines() {
    for tail in [OVER_COMMENT, OVER_OPENER] {
        check(
            "",
            (FRONT, FRONT_HTML),
            &[0, 6, 32, 36, 48, 400, 3000],
            tail,
        );
    }
}

#[test]
fn an_image_behind_entries_that_stay_open() {
    for front in ["x ![\n", "a [ b\n", "a *b\n", "{* :n[ ![\n"] {
        check(front, (FRONT, FRONT_HTML), &[0, 36, 60, 300], OVER_COMMENT);
    }
}

#[test]
fn an_image_from_a_line_with_two_openers_to_the_end() {
    let source = format!(
        "{}x ![ %% ]![y ]\n{}x ![a %% ]\ny %% ]\n](u)",
        FRONT.repeat(40),
        FRONT.repeat(49)
    );
    let html = format!(
        "<p>{}x <img src=\"u\" alt=\" %% ]![y ]\n{}x ![a %% ]\ny %% ]\n\"></p>",
        FRONT_HTML.repeat(40),
        FRONT.repeat(49)
    );
    assert_eq!(render(&source), html);
}

/// The last image was lost behind these since the reads for them used up the bound.
#[test]
fn an_image_behind_lines_with_a_note_or_a_cut_label() {
    let tail = (
        "![a %% [\n![b %% ]](u)",
        "<img src=\"u\" alt=\"a %% [\n![b %% ]\">",
    );
    for pair in [
        ("![ %% ^[n]\n", "![\n"),
        ("![ %% ]\nx [k][ %%\ny []\n", "![\nx [k][\ny []\n"),
        ("![ %% ]\nx %% [^\ny []\n", "![\nx\ny []\n"),
    ] {
        check("", pair, &[1, 12, 48], tail);
    }
}

/// The open note keeps all of it in one part.
#[test]
fn an_image_behind_a_note_that_stays_open() {
    let front = format!("{} ^[\n", "a".repeat(2500));
    check(&front, (FRONT, FRONT_HTML), &[0, 7, 14], OVER_OPENER);
}

#[test]
fn an_extension_that_closes_behind_many_parts() {
    let source = format!(":note[ a\n{}b]", FRONT.repeat(60));
    let html = format!(
        "<p><span class=\"ext-note\"> a\n{}b</span></p>",
        FRONT_HTML.repeat(60)
    );
    assert_eq!(render(&source), html);
}

/// Each group leaves an opener open, so only the end of the content tells that none covers a `%%`.
#[test]
fn an_image_behind_groups_that_each_leave_an_opener_open() {
    let group = ("![ %% ]\nx [k][ %%\ny []\n", "![\nx [k][\ny []\n");
    check("", group, &[1, 75, 100, 150, 300, 3000], OVER_COMMENT);
    check("[*a [*a\n", group, &[60, 150, 300], OVER_COMMENT);
    // The last line closes one of the brackets, but forms no image.
    let closing = ("![ %% ]\nx [k][ %%\ny []\nz ]\n", "![\nx [k][\ny []\nz ]\n");
    check("", closing, &[1, 60, 100], OVER_COMMENT);
}

#[test]
fn an_open_image_takes_the_groups_that_leave_an_opener_open() {
    let group = "![ %% ]\nx [k][ %%\ny []\n";
    for count in [10, 150] {
        let groups = group.repeat(count);
        let source = format!("{}x ![\n{groups}](u)", group.repeat(20));
        let html = render(&source);
        assert!(
            html.ends_with(&format!("x <img src=\"u\" alt=\"\n{groups}\"></p>")),
            "{html}"
        );
    }
}
