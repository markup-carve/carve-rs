//! C2-I-077, C2-B-234 (carve#8547): the block pass tells which lines a heading, a caption or a term
//! holds, and where the text of each line starts.
use carve::lint::{LintOptions, lint};

fn starts(source: &str) -> Vec<u32> {
    lint(source, &LintOptions::default())
        .iter()
        .filter(|finding| finding.code == "comment-in-reference-label")
        .map(|finding| finding.pos.expect("position").start_offset)
        .collect()
}

fn check(cases: &[(&str, &[u32])]) {
    for (source, expected) in cases {
        assert_eq!(starts(source), *expected, "{source:?}");
        let crlf = source.replace('\n', "\r\n");
        assert_eq!(starts(&crlf).len(), expected.len(), "{crlf:?}");
    }
}

#[test]
fn a_label_opens_behind_an_image_whose_alt_text_takes_a_comment() {
    check(&[("![x %% ][\n> %% b]", &[11])]);
}

#[test]
fn a_comment_line_that_would_end_the_caption_stands_in_no_label() {
    check(&[
        ("| a |\n^ [x][k\n%% b]", &[]),
        ("| a |\n^ [x][k\n %% b]", &[15]),
    ]);
}

#[test]
fn a_marker_behind_a_tab() {
    check(&[
        ("\t== [x][k\n\t%% b]", &[]),
        ("\t== [x][k\n\t %% b]", &[12]),
        ("\t== ![x %% ][\n\t %% b]", &[16]),
        ("| a |\n\t^ [x][k\n\t%% b]", &[]),
        ("\t:: [x][k\n\t%% b]\n\t: d", &[]),
    ]);
}

#[test]
fn a_marker_in_a_quote_inside_an_item() {
    check(&[
        ("- > == ![x %% ][\n  >  %% b]", &[22]),
        ("- > == ![x %% ][\n  > %% b]", &[]),
        ("- > == ![x %% ][\n>  %% b]", &[]),
        ("- > | a |\n  > ^ ![x %% ][\n  >  %% b]", &[31]),
    ]);
}

#[test]
fn a_marker_with_attributes_behind_a_key_or_below_a_plus() {
    check(&[
        ("-{.a} == ![x %% ][\n      %% b]", &[]),
        ("-{.a} == ![x %% ][\n       %% b]", &[26]),
        ("[^a>b]: == ![x %% ][\n         %% b]", &[30]),
        ("- a\n+\n== ![x %% ][\n%% b]", &[]),
        ("- a\n+\n== ![x %% ][\n %% b]", &[20]),
        ("> a\n+\n{#id}\n   == ![x %% ][\n >     %% b]", &[35]),
    ]);
}

#[test]
fn the_quote_mark_of_a_lazy_line_is_text() {
    check(&[
        ("- > {% ![x\n> %% foo\n%} %% ][\n%% b]", &[]),
        (
            "> a\n+\n| a |\n^ {% ![x\n > %% foo\n %} %% ][\n\t%% b]",
            &[],
        ),
        // The comment on the first line asks for the content before the lazy line does.
        (
            "- > [x][k %% b]\n  > {% ![x\n> %% foo\n%} %% ][\n%% b]",
            &[9],
        ),
        ("- > {% ![x\n  > %% foo\n%} %% ][\n%% b]", &[31]),
    ]);
}
