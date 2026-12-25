//! C2-I-074: a note with an image reads the same behind any number of images that stay open
//! (carve#8710). Each note stays open while every caret pair opens.

const NOTE_IN_IMAGE: &str = "![^[ %% ]\n![[^x][[ %% ]](u)]\n";
const IMAGE: &str = "<img src=\"u\" alt=\"[^x][[ %% ]\">";

fn render(source: &str) -> String {
    carve::render(source, &carve::RenderOptions::default())
}

#[test]
fn each_repetition_is_a_note_with_an_image() {
    // C2-I-118: each repetition leaves one image open, so the last bracket of number 198 finds no
    // room.
    for (count, notes) in [
        (1, 1),
        (20, 20),
        (50, 50),
        (90, 90),
        (150, 150),
        (197, 197),
        (198, 197),
        (500, 197),
    ] {
        let html = render(&NOTE_IN_IMAGE.repeat(count));
        assert_eq!(html.matches(IMAGE).count(), notes, "{count} times");
        for note in 1..=notes {
            let line = format!(
                "![<a id=\"fnref{note}\" href=\"#fn{note}\" role=\"doc-noteref\"><sup>{note}</sup></a>"
            );
            assert!(html.contains(&line), "note {note} of {count}");
        }
    }
}

#[test]
fn paragraphs_of_them_have_no_bound() {
    let paragraph = NOTE_IN_IMAGE.repeat(100) + "\n";
    let html = render(&paragraph.repeat(20));
    assert_eq!(html.matches(IMAGE).count(), 2000);
}

#[test]
fn the_image_behind_them_keeps_its_alt_text() {
    let html = render(&(NOTE_IN_IMAGE.repeat(150) + "![a %% b](v)\n"));
    assert!(html.contains("<img src=\"v\" alt=\"a %% b\">"));
}

/// A pass that stops in an open note in vain leaves the parts behind it as many reads as before.
#[test]
fn a_stop_in_vain_costs_no_image() {
    let notes = "^[x [^x] %% [\n]\n".repeat(12);
    let html = render(&format!(
        "![a]\n{notes}{}",
        "x ![ %% ]\nx ![a %% [\n![b %% ]](u)\n".repeat(110)
    ));
    assert_eq!(html.matches("<img").count(), 110);
}

/// More parts than needed would use up the reads that the last notes need.
#[test]
fn other_notes_between_them_cost_no_image() {
    let between = "^[x [^x] %% [\n]\n".repeat(26);
    let unit = NOTE_IN_IMAGE.repeat(8);
    let html = render(&format!("{unit}{between}{unit}{}", "a".repeat(800)));
    assert_eq!(html.matches(IMAGE).count(), 16);
    assert_eq!(html.matches("role=\"doc-noteref\"").count(), 42);
}

/// The part of one repetition takes its first `%%` as a comment. The last read of the whole asks for
/// it again behind the notes in front.
#[test]
fn a_comment_of_a_part_stays_one_in_the_whole() {
    let html = render(&"!]][^[ %% ]\n![[^x][[ %% ]](u)*}]\n".repeat(60));
    assert_eq!(html.matches(IMAGE).count(), 60);
}
