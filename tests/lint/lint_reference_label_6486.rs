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
fn what_stands_around_the_label_still_decides() {
    // The note closes below, so the caret pair in it is a bracket.
    assert_eq!(starts("^[ [^a %% b]\n]"), [0; 0]);
    // A link in a note may have a label.
    assert_eq!(starts("^[ [x][k %% b]\n]"), [8]);
    // The image closes below and takes the brackets as alt text.
    assert_eq!(starts("![ [^a %% b]\n](u)"), [0; 0]);
    // The caret pair is a bracket with a link tail, so the note closes on the last line.
    assert_eq!(starts("^[n [^a %% b]\n]\n[^a %% b](u)\n]"), [0; 0]);
    // The second comment settles, and the image closes behind it.
    assert_eq!(starts("![ [x][k %% b]\n %% b]]\n](u)"), [0; 0]);
    // The bracket of the last line is no opener, so its tail makes the image.
    assert_eq!(starts("![b [x][k %% b]\n\\[^a %% b](u)"), [0; 0]);
    // The link tail takes the last `[`, so the note closes.
    assert_eq!(starts("^[ [^a %% b](u[) ]"), [0; 0]);
    // The text behind the label closes the note.
    assert_eq!(starts("^[ [^a %% b] ]"), [0; 0]);
    // A label over two lines takes brackets of the next line, so the note closes.
    assert_eq!(starts("^[ [^a[ %% b]\n[x][k\n[[x] ]"), [0; 0]);
    // The brackets in a link destination do not pair, so the image closes.
    assert_eq!(starts("![ [x][k %% b]\n%% ]]\n[x](a]b[)](u)"), [0; 0]);
    // At the depth cap `[x]` opens nothing, so its `]` closes the note.
    let open = "[".repeat(199);
    assert_eq!(starts(&format!("{open} ^[ [^a %% b] [x]")), [0; 0]);
}
