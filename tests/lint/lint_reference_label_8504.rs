//! C2-I-077, C2-I-089 (carve#8504): the finding stands where the brackets form a label once the
//! comment is read as text, across the lines of the content (CC-8550 to CC-8556).
use carve::lint::{LintOptions, lint};

fn starts(source: &str) -> Vec<u32> {
    lint(source, &LintOptions::default())
        .iter()
        .filter(|finding| finding.code == "comment-in-reference-label")
        .map(|finding| finding.pos.expect("position").start_offset)
        .collect()
}

#[test]
fn a_label_behind_text_notes_and_earlier_lines_is_reported() {
    for (source, start) in [
        // A note opener that never closes is text, so `[^a` opens a footnote label.
        ("^[see [x][^a %% b]", 12),
        ("x ^[a [^b %% c] y", 9),
        // A braced comment leaves the word before it to decide, also when the second one wraps.
        ("foo{% first %}{% second\nline %}:s[x][label %% b]", 42),
        // C2-I-080: the pair and the label may open on an earlier line.
        ("[x\ny][k %% b]", 7),
        ("[x][k\nfoo %% b]", 9),
        ("> [x][k\n> foo %% b]", 13),
        ("> - [x\n>   y][k %% b]", 15),
        ("- [x][k\n  foo %% b]", 13),
        // An atom that opens in the comment text hides the `]` in it, so the note stays open.
        ("^[note\n[^a %% b] {% ]\nc %}", 10),
        ("^[note\n[^a %% b] `foo\n]`", 10),
        ("^[note [^a %% b] [x][y][a](url \"see ] here\")", 10),
        // The shapes of carve#8527: which caret pairs a text note leaves ordinary.
        ("^[n][a ^[see [^x][label %% b]]]", 23),
        ("^[a [^x ^[a [x]][k %% b]", 18),
        ("^[a ^[inner][a %% b][a[b]]", 14),
        ("^[see [^a %% b] {% ]\n> %% remark\n> c %}", 9),
        ("^[note :s[[^a %% b]][x](a]b)", 13),
        ("^[note [^a %% b][[x][y](a]b)", 10),
        // C2-B-169: only a code span hides the bar of a row.
        ("| a | b |\n+ {% | [x][k %} %% b] |", 25),
        // A CRLF ends its line, so the second label is empty.
        ("[x][\r\n][k %% b]", 9),
        ("- ::ext[[x][k %% b]]{.a}", 13),
        ("{.a}\n::ext[[x][k %% b]]", 16),
        ("- {.a}\n  ::ext[[x][k %% b]]", 20),
        ("> {.a}\n> ::ext[[x][k %% b]]", 20),
        // Offsets behind a NUL count the source bytes.
        ("\0\n\n[x][a %% b]", 8),
        ("a\0 [x][a %% b]", 8),
    ] {
        assert_eq!(starts(source), [start], "{source:?}");
    }
    // Each comment is read as text on its own.
    assert_eq!(starts("[x][k %% b]\n[^n %% b]"), [5, 15]);
}

#[test]
fn a_bracket_in_a_note_or_behind_one_is_no_label() {
    for source in [
        // Inside a note that opened on an earlier line `[^` opens no footnote reference.
        "^[note\n[^foo %% b]\n]]",
        "^[note\n[^foo %% b]\n]",
        // The outer opener is text, so `^[inner]` is a note, and a note takes no label.
        "^[see ^[inner][a %% b]",
        // The `]` that ends the caret pair lets the next bracket open a label, and the note closes.
        "^[note [^a %% b][part [1]]",
        "^[see [^a %% b][a[b]](u)",
        // C2-B-138: no atom runs past a line that holds only a comment.
        "^[note [^a %% b] {% ]\n%% remark\nc %}",
        "^[note [^a %% b] `a ]\nend` ] `next`",
        // The bracket of a leaf extension is no part of its label.
        "::ext[^[`][^x` %% b]]",
        "> ::ext[^[`][^x` %% b]]",
        "- ::ext[^[`][^x` %% b]]",
        "1. ::ext[^[`][^x` %% b]]",
        "[^a]: ::ext[^[`][^x` %% b]]",
        // C2-I-074: the image closes on the next line and takes the brackets as alt text.
        "![[x\ny][[ %% b]\n](u)",
        // C2-B-138: a comment-only line read as text no longer bars the atom around it.
        "x {% foo [x][a\n%% b] %}",
        "x `foo [x][a\n%% b] `",
        // The shapes of carve#8527.
        "^[a [^n [x][q][k\nz %% b]]",
        "^[note [^a %% b] {% ]\n%} [x][a\n[b]]",
        "^[note [^a %% b] {% ]\nc %} [x\ny](link) ]",
        "^[note [^a %% b] {% 100%%} ]\nx %}",
        "^[note [^a %% b] {% ]\nx %} {% [\n>%% text\nx %} ]",
    ] {
        assert_eq!(starts(source), [0; 0], "{source:?}");
    }
}

#[test]
fn many_comments_in_one_content_all_read_alike() {
    // Behind a text `^[` every comment asks for the whole paragraph, up to the limit on second
    // reads; past it a comment is read with the text near it.
    let text_notes = "^[see [x][^a %% b]\n".repeat(1_000);
    assert_eq!(starts(&text_notes).len(), 1_000);
    let notes = "^[note [^foo %% b]\n]\n".repeat(1_000);
    assert_eq!(starts(&notes), [0; 0]);
    let long = format!("[x][{}%% b]\n", "word ".repeat(60)).repeat(40);
    assert_eq!(starts(&long).len(), 40);
    let image = format!("![x][k\n{}%% b]\n]\n", "word ".repeat(60)).repeat(40);
    assert_eq!(starts(&image).len(), 40);
    let wrapped = "[x\ny][k %% b]\n".repeat(1_000);
    assert_eq!(starts(&wrapped).len(), 1_000);
    let nested = format!(
        "^[note {}[^a %% b{}",
        "[".repeat(50_000),
        "]".repeat(50_001)
    );
    assert_eq!(starts(&nested), [0; 0]);
}
