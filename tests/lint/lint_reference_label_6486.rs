//! C2-I-077 (carve-rs#6486): most comments are settled by the first read of the content, so a long
//! paragraph of open brackets needs no second read for each.
use carve::lint::{LintOptions, lint};

fn starts(source: &str) -> Vec<u32> {
    lint(source, &LintOptions::default())
        .iter()
        .filter(|finding| finding.code == "comment-in-reference-label")
        .map(|finding| finding.pos.expect("position").start_offset)
        .collect()
}

#[test]
fn the_bracket_of_an_image_opens_no_footnote_label() {
    assert_eq!(starts("![^[ %% ]"), [0; 0]);
    assert_eq!(starts(&"![^[ %% ]\n".repeat(400)), [0; 0]);
    // The backslash takes the `!`, so `[^` opens the label.
    assert_eq!(starts(r"\![^a %% b]"), [5]);
    assert_eq!(starts(r"\\![^a %% b]"), [0; 0]);
}

#[test]
fn a_label_among_open_brackets_is_reported_on_every_line() {
    for line in ["![^[ [^a %% b]\n", "![ [^a %% b]\n", "^[ [x][k %% b]\n"] {
        for lines in [1, 12, 60] {
            let at = line.find(" %%").expect("comment");
            let expected: Vec<_> = (0..lines)
                .map(|n| u32::try_from(n * line.len() + at).expect("offset"))
                .collect();
            assert_eq!(starts(&line.repeat(lines)), expected, "{lines} of {line:?}");
        }
    }
}

#[test]
fn what_closes_around_the_label_still_decides() {
    // At the depth cap `[x]` opens nothing, so its `]` closes the note.
    let capped = format!("{} ^[ [^a %% b] [x]", "[".repeat(199));
    for source in [
        // The note closes below, so the caret pair in it is a bracket.
        "^[ [^a %% b]\n]",
        // The image closes below and takes the brackets as alt text.
        "![ [^a %% b]\n](u)",
        // The caret pair is a bracket with a link tail, so the note closes on the last line.
        "^[n [^a %% b]\n]\n[^a %% b](u)\n]",
        // The second comment settles, and the image closes behind it.
        "![ [x][k %% b]\n %% b]]\n](u)",
        // The bracket of the last line is no opener, so its tail makes the image.
        "![b [x][k %% b]\n\\[^a %% b](u)",
        // The link tail takes the last `[`, so the note closes.
        "^[ [^a %% b](u[) ]",
        // The text behind the label closes the note.
        "^[ [^a %% b] ]",
        // A label over two lines takes brackets of the next line, so the note closes.
        "^[ [^a[ %% b]\n[x][k\n[[x] ]",
        // The brackets in a link destination do not pair, so the image closes.
        "![ [x][k %% b]\n%% ]]\n[x](a]b[)](u)",
        // The note closes only without the comment. Then `[^c]` is a bracket and `[x]` its label.
        "^[[^c][x][k %% b]\n]",
        "^[ ^[ ][x][k %% b]\n]",
        // And here the brackets are the title of a link.
        "^[[^c](u \"[x][k %% b]\")\n]",
        // The note never closed in the first read.
        "^[[^c]([)[^a %% b]\n]",
        "^[[^a %% b]\n![^[[]][[]]]",
        &capped,
    ] {
        assert_eq!(starts(source), [0; 0], "{source:?}");
    }
    // A link in a note may have a label.
    assert_eq!(starts("^[ [x][k %% b]\n]"), [8]);
    assert_eq!(starts("^[[^c] [x][k %% b]\n]"), [12]);
}
