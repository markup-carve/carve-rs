//! carve#8723: images over several lines form behind any number of notes that never close
//! (C2-I-074, C2-I-089).
fn to_html(source: &str) -> String {
    carve::render(source, &carve::RenderOptions::default())
}

const TEXT_NOTE: &str = "![a %% ]\nx %% [^\n![b %% [[]](u)\n^[[^`]]`\n";
const OPEN_NOTE: &str = "^[![a %% ]\nx %% [^\n![b %% [[]](u)\n";

fn images(source: &str) -> usize {
    to_html(source).matches("<img").count()
}

#[test]
fn each_image_of_the_groups_forms() {
    for count in [1, 15, 35, 60, 100] {
        assert_eq!(
            images(&TEXT_NOTE.repeat(count)),
            count,
            "{count} notes that are text"
        );
        assert_eq!(
            images(&OPEN_NOTE.repeat(count)),
            count,
            "{count} open notes"
        );
    }
}

#[test]
fn past_the_depth_limit_the_images_in_front_stay() {
    assert_eq!(images(&TEXT_NOTE.repeat(1000)), 199);
    assert_eq!(images(&OPEN_NOTE.repeat(250)), 198);
}

#[test]
fn one_group_reads_as_before() {
    let html = to_html(OPEN_NOTE);
    assert!(
        html.contains("^[<img src=\"u\" alt=\"a %% ]\nx %% [^\n![b %% [[]\">"),
        "{html}"
    );
}

/// A `%%` behind the end of a part takes the openers that kept the note in front open.
#[test]
fn a_comment_behind_a_note_may_close_it() {
    let front = "x ![ %% ]\ny ]\n".repeat(40);
    let html = to_html(&format!(
        "{front}x ^[![[^] %% ]\ny %% [[\nz %% ](u)\nw ](v)"
    ));
    assert_eq!(html.matches("<img src=\"u\"").count(), 1, "{html}");
}

#[test]
fn a_bracket_that_closed_nothing_before_may_close_a_note() {
    let front = "x ![ %% ]\ny ]\n".repeat(40);
    let html = to_html(&format!("{front}^[![[^] %%]\n[^![[ %%]](u)\n"));
    assert!(html.contains("<img src=\"u\" alt=\"[ %%]\">"), "{html}");
}
