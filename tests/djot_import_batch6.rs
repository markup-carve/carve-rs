//! Djot import batch 6: parity with djot.js 0.3.2 and carve-js main.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn source(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

fn check(cases: &[(&str, &str)]) {
    for (input, expected) in cases {
        assert_eq!(source(input), *expected, "{input:?}");
    }
}

/// carve-rs#5220: a bare `^` label is a link label, not a note.
#[test]
fn caret_label_is_a_link_label() {
    check(&[
        ("[r]: /u\n\n[^][r]\n", "[\\^](/u)\n"),
        ("[x][^]\n\n[^]: /u\n", "[x](/u)\n"),
        ("[^]: /u\n\n[^][]\n", "[\\^](/u)\n"),
        ("![^][r]\n\n[r]: /u\n", "![^](/u)\n"),
        ("> [^]: /u\n\n[x][^]\n", ">\n\n[x](/u)\n"),
    ]);
}

/// carve-rs#5217: a raw format holding a backtick is no raw attribute.
#[test]
fn raw_format_rejects_a_backtick() {
    check(&[
        ("![`x`{=a`b}](u)\n", "![`x`{=a`b}](u)`\n"),
        ("> ![`x`{=a`b}](u)\n", "> ![`x`{=a`b}](u)`\n"),
        ("- ![`x`{=a`b}](u)\n", "- ![`x`{=a`b}](u)`\n"),
        ("[`x`{=a`b}](u)\n", "[`x`{=a`b}](u)`\n"),
    ]);
}

/// carve-rs#5213: a row cell ends at a pipe outside verbatim; an attribute
/// being read hides its backticks but not its pipes, as in djot.js.
#[test]
fn table_rows_split_cells_like_djot() {
    check(&[
        ("| a{title=\"`x|y`\"} |\n", "\\| [a]{title=\"`x|y`\"} |\n"),
        ("> | a{title=\"`x|y`\"} |\n", "> \\| [a]{title=\"`x|y`\"} |\n"),
        ("- | a{title=\"`x|y`\"} |\n", "- \\| [a]{title=\"`x|y`\"} |\n"),
        (
            "| a |\n| b{title=\"`x|y`\"} |\n",
            "| a |\n\n\\| [b]{title=\"`x|y`\"} |\n",
        ),
        ("| a{title=\"`x\"} |\n", "| [a]{title=`x} |\n"),
        ("| a{title=\"`x\"} b` |\n", "| [a]{title=`x} b` |`\n"),
        ("| `x|y` |\n", "| `x|y` |\n"),
    ]);
}
