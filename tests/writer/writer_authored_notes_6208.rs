//! Notes and link texts whose carets and brackets keep the form of C2-W-088 (carve-rs#6208, carve#8659, carve#8700,
//! carve#8666, carve-rs#6144).
use crate::tree_losses::{NODE, block, check, text};
use carve::api::{Carve, Error, FormatOptions};
use serde_json::json;

fn formats_as(source: &str, formatted: &str) -> Result<(), Error> {
    let carve = Carve::new();
    for input in [source, formatted] {
        let written = carve.format_with_diagnostics(input, &FormatOptions::default())?;
        assert_eq!(written.source, format!("{formatted}\n"), "{input:?}");
    }
    Ok(())
}

/// C2-W-088: the authored block comes before any kind rescue, and a restored block takes no backslash on its pipe.
#[test]
fn an_authored_block_behind_an_escaped_note_opener_stays() -> Result<(), Error> {
    for source in [
        r"\^[a [^ *b*](/u) [^[b]](/u)",
        r"| \^[ [^[%%]](/u) *t*",
        r"\^[a [^ /b/](/u) [^[b]](/u)",
        r"| \^[ [^[%%]](/u) /t/",
    ] {
        formats_as(source, source)?;
    }
    Ok(())
}

/// C2-W-088: only the reported openers take a backslash, so a balanced pair before a caret label stays bare.
#[test]
fn a_balanced_pair_before_a_caret_label_stays_bare() -> Result<(), Error> {
    formats_as(r"\^[[x] [^](/u) [^b](/u)", r"\^[[x] \[^](/u) [^b](/u)")?;
    formats_as(
        r#"\^[[][^]()(/u){.clsk="a b"=}"#,
        r#"\^[[]\[^]()(\/u){.clsk="a b"=}"#,
    )
}

/// C2-W-097: the alt keeps its form where that form reads back in the document, as only behind an open note.
#[test]
fn an_alt_that_reads_back_behind_an_open_note_stays() -> Result<(), Error> {
    for source in [r"^[![[^ x\][]]xx](u)", "^[![[^ x][^y[x]]](u)"] {
        formats_as(source, source)?;
    }
    Ok(())
}

/// C2-I-089, C2-W-166: in an inline footnote a `[^` opens no label, so an alt whose brackets pair stays bare (carve#8980).
#[test]
fn a_paired_alt_in_an_inline_footnote_stays_bare() -> Result<(), Error> {
    for source in [
        "^[![[^[b] c] d](u)]",
        "x ^[a *![[^[b] c] d](u)* z] y",
        "- ^[![[^[b] c] d][k] ![[^ x][^y[x]]](u)]\n\n[k]: /u",
        "| ^[![[^[b] c] d](u)] |",
        "^[![[^[b] c] d](u)] ![b](u)",
    ] {
        formats_as(source, source)?;
    }
    // Outside the note the same alt needs its escapes.
    formats_as(
        r"^[![[^[b] c] d](u)] ![\[^\[b\] c\] d](u)",
        r"^[![[^[b] c] d](u)] ![\[^\[b\] c\] d](u)",
    )
}

/// C2-W-097: an alt whose named form does not read back takes the next one that does in the note, as outside of one.
#[test]
fn an_alt_in_an_inline_footnote_takes_its_first_form_that_reads_back() -> Result<(), Error> {
    formats_as(
        r"^[![\[^ \[x \[\]\]\]\[k\]\[\[\]\]{.c}\]{.c}](u)]",
        r"^[![[^ [x []]][k][[]]{.c}\]{.c}](u)]",
    )
}

/// C2-W-024: a lazy line may leave out a quote mark; a line that keeps all of them takes the content column.
#[test]
fn only_a_line_without_all_its_quote_marks_keeps_its_prefix() -> Result<(), Error> {
    for (source, formatted) in [
        ("::: foo\n> - [\n- ][]", "::: foo\n> - [\n- ][]\n:::"),
        (
            "::: foo\n> - [\n- ][]\n> x",
            "::: foo\n> - [\n- ][]\n>   x\n:::",
        ),
        ("> - [\n- ][]\n> x", "> - [\n- ][]\n>   x"),
        (
            "- ::: foo\n  > - [\n  - ][]\n- b",
            "- ::: foo\n  > - [\n  - ][]\n  :::\n- b",
        ),
    ] {
        formats_as(source, formatted)?;
    }
    Ok(())
}

/// C2-I-055: the braced pair inside the key takes the first closer, so the braces of the outer pair keep it whole.
#[test]
fn a_raw_value_that_holds_a_braced_pair_keeps_the_outer_braces() -> Result<(), Error> {
    for (kind, key, source) in [
        ("strong", "x{*abc*}b*", "{*x{*abc*}b*{:fr}*}\n"),
        ("strong", "x{*a*}{*b*}c*", "{*x{*a*}{*b*}c*{:fr}*}\n"),
        ("emphasis", "x{/abc/}b/", "{/x{/abc/}b/{:fr}/}\n"),
        ("strong", "x{*a*}b*}c*", "*x{*a*}b*}c*{:fr}*\n"),
    ] {
        let word = json!({"type": "abbreviation", "namespace": "abbr", "key": key, "lang": "fr"});
        let pair = block(kind, &json!([word]));
        check(
            &[block("paragraph", &json!([pair]))],
            source,
            &[(NODE, "/0/0/0")],
        )?;
    }
    let plain = block("strong", &json!([text("b")]));
    check(&[block("paragraph", &json!([plain]))], "*b*\n", &[])
}
