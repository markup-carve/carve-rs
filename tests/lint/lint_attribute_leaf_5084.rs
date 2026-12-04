//! carve-rs#5084: the attribute-line branch of `block-opener-without-blank-line` reads the first text line of its
//! own leaf, as carve-js does (C2-B-019, C2-B-102).

use carve::lint::{LintOptions, lint};

const CODE: &str = "block-opener-without-blank-line";

fn reported(source: &str) -> Vec<&str> {
    lint(source, &LintOptions::default())
        .into_iter()
        .filter(|finding| finding.code == CODE)
        .map(|finding| {
            let pos = finding.pos.unwrap();
            &source[pos.start_offset as usize..pos.end_offset as usize]
        })
        .collect()
}

#[test]
fn stacked_attribute_lines_above_a_later_paragraph_are_no_text() {
    for source in [
        "# h\n\n{.a}\n{#b}\npara\n",
        "x\n\n{.a}\n%% c\n{.b}\npara\n",
        ">\n  {.b}\n{key=v}\n  y\n",
        "p\n\n> {.a}\n> {.b}\n> q\n",
    ] {
        assert_eq!(reported(source), Vec::<&str>::new(), "{source:?}");
    }
}

#[test]
fn stacked_attribute_lines_read_as_text_report_after_the_first() {
    for (source, expected) in [
        ("{.a}\n{.b}\n\n- x\n", vec!["{.b}"]),
        ("{.a}\n{.b}\n\nx\n", vec!["{.b}"]),
        ("{.a}\n{.b}\n", vec!["{.b}"]),
        ("> {.a}\n> {.b}\n>\n- x\n", vec!["{.b}"]),
        ("{.a}\ntext\n{.b}\nmore\n", vec!["{.b}"]),
    ] {
        assert_eq!(reported(source), expected, "{source:?}");
    }
}
