//! Djot import batch 6: parity with djot.js 0.3.2 and carve-js main.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options};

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
        (
            "> | a{title=\"`x|y`\"} |\n",
            "> \\| [a]{title=\"`x|y`\"} |\n",
        ),
        (
            "- | a{title=\"`x|y`\"} |\n",
            "- \\| [a]{title=\"`x|y`\"} |\n",
        ),
        (
            "| a |\n| b{title=\"`x|y`\"} |\n",
            "| a |\n\n\\| [b]{title=\"`x|y`\"} |\n",
        ),
        ("| a{title=\"`x\"} |\n", "| [a]{title=`x} |\n"),
        ("| a{title=\"`x\"} b` |\n", "| [a]{title=`x} b` |`\n"),
        ("| `x|y` |\n", "| `x|y` |\n"),
    ]);
}

/// carve-rs#5214: nested notes keep their continuation paragraphs.
#[test]
fn nested_notes_keep_their_paragraphs() {
    check(&[
        (
            "[^a]: a\n\n  [^m]: m\n\n   {.c}\n   [^n]: note\n\n   more\n\n  tail\n\nx[^n][^m][^a]\n",
            "[^a]: a\n\n  tail\n\n[^m]: m\n\n  more\n\n[^n]: note\n\nx[^n][^m][^a]\n",
        ),
        (
            "[^a]: a\n\n  [^m]: m\n\n   more\n\n  tail\n\nx[^m][^a]\n",
            "[^a]: a\n\n  tail\n\n[^m]: m\n\n  more\n\nx[^m][^a]\n",
        ),
        (
            "- [^a]: a\n\n    [^b]: b\n\n     c\n\n   d\n\nz[^a][^b]\n",
            "- %%\n\n[^a]: a\n\n  d\n\n[^b]: b\n\n  c\n\nz[^a][^b]\n",
        ),
    ]);
}

/// carve-rs#5215: an indented quote line after a finished attribute block
/// continues the quote; only an unfinished block keeps it literal.
#[test]
fn quote_line_after_finished_attributes_continues_the_quote() {
    check(&[
        (
            "- > {.c}\n  > [^n]: note\n\nx[^n]\n",
            "- >\n\n[^n]: note\n\nx[^n]\n",
        ),
        ("- > {.c}\n  > para\n", "- > {.c}\n  > para\n"),
        ("> {.c}\n > para\n", "> {.c}\n> para\n"),
        ("- > {.c}\n  > {.d}\n  > para\n", "- > {.c .d}\n  > para\n"),
        ("> - {% x\n  > y %}\n", "> - \\{% x\n>   > y %}\n"),
    ]);
}

/// carve-rs#5219: a form feed is content in djot.js, so an alt line holding
/// one keeps the image; the writer cannot spell that alt.
#[test]
fn form_feed_alt_line_keeps_the_image() {
    let host = Carve::new();
    let result = host
        .import_from(
            "![*a*\n\x0c\nb](/u)",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    assert_eq!(
        host.render_tree(&result.tree, &Options::default()).unwrap(),
        "<img src=\"/u\" alt=\"a\n\x0c\nb\">"
    );
    assert!(
        result
            .diagnostics
            .iter()
            .any(|d| d.code == "field-unspellable"),
        "{:?}",
        result.diagnostics
    );
    check(&[("\x0c# h\n", "\\# h\n"), ("- a\n\x0c\n- b\n", "- a\n- b\n")]);
}

/// carve-rs#5212: the link's own class replaces the definition's (djot.js merges
/// per key). A group closed into a div no longer reaches the link (carve#7402, REG-RS5212).
#[test]
fn reference_definition_attributes_merge_per_key() {
    check(&[
        (
            "::: box\n{.a}\n:::\n[r]: /u\n\n[x][r]\n",
            "::: box\n\n:::\n\n[x](/u)\n",
        ),
        (
            "{.a title=\"a|b\"}\n[^n]:/u\n\n[x][^n]{.b}\n",
            "[x](/u \"a|b\"){.b}\n",
        ),
        ("{.a #d}\n[r]: /u\n\n[x][r]{.b .c}\n", "[x](/u){#d .b .c}\n"),
        ("{.a}\n[r]: /u\n\n![x][r]{.b}\n", "![x](/u){.b}\n"),
        ("{.a}\n[r]: /u\n\n[x][r]{#i}\n", "[x](/u){#i .a}\n"),
    ]);
}

/// carve-rs#5216: a definition destination ends at its line, so the next
/// line stays list text (already right on main; locked here).
#[test]
fn definition_destination_ends_at_its_line() {
    check(&[
        (
            "- [r]:/u_r`d\n  _tail\n\n[x][r]\n",
            "- _tail\n\n[x](/u_r%60d)\n",
        ),
        (
            "- [r]: /u_r`d\n  _tail\n\n[x][r]\n",
            "- _tail\n\n[x](/u_r%60d)\n",
        ),
    ]);
}
