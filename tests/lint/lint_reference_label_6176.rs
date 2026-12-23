//! C2-I-077 with C2-I-074: a comment behind an open image may turn into alt text in the second read,
//! so the lines below decide the label too.
use carve::lint::{LintOptions, lint};

fn starts(source: &str) -> Vec<u32> {
    lint(source, &LintOptions::default())
        .iter()
        .filter(|finding| finding.code == "comment-in-reference-label")
        .map(|finding| finding.pos.expect("position").start_offset)
        .collect()
}

#[test]
fn a_backtick_below_the_comment_may_hide_the_label() {
    assert_eq!(starts("![ %%`\n]`x`][ %%]\n[`"), [0; 0]);
    assert_eq!(starts("![ %%`\n][`x`][ %%]\n[`"), [0; 0]);
    // Nothing closes the last code span here.
    assert_eq!(starts("![ %%`\n]`x`][ %%]\n["), [13]);
}

#[test]
fn a_bracket_in_the_comment_before_may_open_the_label() {
    assert_eq!(starts("![a %% [\n] ][k %% b]"), [14]);
    assert_eq!(starts("![a %% x\n] ][k %% b]"), [0; 0]);
}

#[test]
fn an_image_that_a_note_in_the_alt_text_may_take_back_decides_the_label() {
    assert_eq!(starts("![ %%^[[^][^](u) [x][[ %%]]"), [0; 0]);
    assert_eq!(starts("![ aa^[[^][^](u) [x][[ %%]]"), [22]);
}

#[test]
fn an_image_with_percent_signs_on_one_line_leaves_the_later_reads_short() {
    let lines = "[x][k %% b]\n]\n".repeat(16);
    let wrapped = format!("[x][k\n{}\nfoo %% b]", "a ".repeat(170));
    for image in [
        "![100%%](u)",
        "![a %% b](u)",
        "![a %% b](u \"^[x]\")",
        r"![a %% b ^\[x\]](u)",
        r"![\*\é %% b](u '^[x]')",
    ] {
        assert_eq!(
            starts(&format!("{image}\n{lines}{wrapped}")).len(),
            17,
            "{image}"
        );
    }
}
