//! C2-W-088, C2-W-125: the bulk and the reported-openers candidate place the backslashes that carve-js places, and a
//! paragraph behind the marker of a lone CR keeps its escapes (C2-W-117).

use crate::tree_losses::{FIELD, NODE, block, check, comment, extension, hard, soft, text};
use carve::api::{Carve, Error, FormatOptions, ParseOptions};
use serde_json::{Value, json};

/// The source `carve fmt` writes and the paths of its reports.
fn fmt(source: &str) -> Result<(String, Vec<String>), Error> {
    let written = Carve::new().format_with_diagnostics(source, &FormatOptions::default())?;
    let lost = written
        .diagnostics
        .iter()
        .map(|entry| format!("{} {}", entry.code, entry.path.as_deref().unwrap_or("")))
        .collect();
    Ok((written.source, lost))
}

/// `source` is written as `expected`, which reads back as the same document and stays as it is.
fn writes(source: &str, expected: &str) -> Result<(), Error> {
    assert_eq!(fmt(source)?, (expected.to_string(), vec![]), "{source:?}");
    assert_eq!(fmt(expected)?.0, expected, "second format of {source:?}");
    let html = |source: &str| Carve::new().render(source, &ParseOptions::default());
    assert_eq!(html(expected)?, html(source)?, "{source:?}");
    Ok(())
}

/// The bare parse reads the line as a leaf extension, which ends its paragraph, and reports the opener behind it.
#[test]
fn an_opener_behind_an_escaped_leaf_extension_takes_its_backslash() -> Result<(), Error> {
    for (source, expected) in [
        ("\\::name[x]\n# x\n", "\\::name[x]\n\\# x\n"),
        ("\\::name[x]\n- x\n", "\\::name[x]\n\\- x\n"),
        (
            "> \\::name[x]{.a}\n> 1. x\n",
            "> \\::name[x]{.a}\n> 1\\. x\n",
        ),
        ("- a\n\n  \\::n[x]\n  > x\n", "- a\n\n  \\::n[x]\n  \\> x\n"),
        (
            "a\n\n\\::n[x]\n- x\n\n\\::m[y]\n# y\n",
            "a\n\n\\::n[x]\n\\- x\n\n\\::m[y]\n\\# y\n",
        ),
    ] {
        writes(source, expected)?;
    }
    Ok(())
}

/// The line is no leaf extension without its backslash, or nothing behind it opens a block.
#[test]
fn a_line_without_an_opener_behind_a_leaf_extension_stays() -> Result<(), Error> {
    for source in [
        "\\::name[x]\n",
        "\\::name[x]\nx\n",
        "\\::n[x] y\n# x\n",
        "z\n\\::n[x]\n# x\n",
        "= \\::name[x]\n",
        "| \\::name[x] |\n",
    ] {
        writes(source, source)?;
    }
    Ok(())
}

#[test]
fn the_candidates_place_the_backslashes_of_carve_js() -> Result<(), Error> {
    for (source, expected) in [
        // One brace frees the whole attribute block.
        ("{k\\=\"{\"}\n", "\\{k=\"{\"}\n"),
        // The fallback keeps the backslash of a comment that a trial placed first.
        ("{=</\\#a> %\\%=}\n", "{=\\</\\#a> \\%%=}\n"),
        // The `=}` is no closer of the `[` in front of it.
        ("[^{=[\\]\\=}=}\n", "\\[^{=[]\\=}=}\n"),
        // The brace behind the character where the texts differ.
        ("/{/{\\/>/}a{!/`/}\n", "{/{/\\{/>/}a\\{!/}`/}\n"),
        // The link of the parse takes the bracket in the label of the tree link.
        ("[x [\\[y](/u)\n", "\\[x [\\[y](/u)\n"),
    ] {
        writes(source, expected)?;
    }
    Ok(())
}

/// C2-W-125 asks for the last brace inside the construct, here that of the deletion. carve-js takes the first one.
#[test]
fn the_last_brace_inside_a_construct_takes_the_backslash() -> Result<(), Error> {
    writes(
        "{+[{*](){~\\`\\{~}e+}`\n",
        "{+[{*](){~\\`\\{~}e+}\\`\n",
    )
}

/// C2-W-016: the item of a lone CR reads back as text, with the lines behind it in the same paragraph.
#[test]
fn an_escape_behind_the_marker_of_a_lone_cr_is_kept() -> Result<(), Error> {
    for (source, expected) in [
        (
            "- \r\r\n- a [a\\](u)](v)\n",
            "- \r\n- a [a\\](u)](v)\n",
        ),
        ("- \r\r\n- [a\\](u)](v)\n", "- \r\n- [a\\](u)](v)\n"),
        ("- \r\r\n- [x \\[y](u)\n", "- \r\n- [x \\[y](u)\n"),
        (
            "- \r\r\n- *b* plain [a\\](u)](v)\n",
            "- \r\n- *b* plain [a\\](u)](v)\n",
        ),
        (
            "- \r\r\n- a\n- b\n  [a\\](u)](v)\n",
            "- \r\n- a\n- b\n  [a\\](u)](v)\n",
        ),
        (
            "1. \r\r\n2. a [a\\](u)](v)\n",
            "1. \r\n2. a [a\\](u)](v)\n",
        ),
        // The paragraph of the CR has the line itself.
        ("- \r\r\n  [a\\](u)](v)\n", "- \r\n  [a\\](u)](v)\n"),
        ("- \r\r\n> [a\\](u)](v)\n", "- \r\n  > [a\\](u)](v)\n"),
    ] {
        let lost = vec!["structure-unspellable /children/0/children/0/children/0/children/0".into()];
        assert_eq!(fmt(source)?, (expected.to_string(), lost), "{source:?}");
    }
    Ok(())
}

/// The quote of a paragraph that only holds a soft break, whose loss stands in front, and a line block.
fn behind_a_loss(line: &Value) -> Value {
    let empty = block("paragraph", &json!([soft()]));
    let lines = json!([block("line", line), block("line", &json!([text("b")]))]);
    block(
        "block_quote",
        &json!([empty, block("line_block", &lines)]),
    )
}

#[test]
fn a_cr_in_front_of_a_hard_break_or_a_comment_of_a_line_block_is_reported() -> Result<(), Error> {
    let first = (NODE, "/0/0/0");
    let cr = (FIELD, "/0/1/0/0/value");
    let written = |line: &str| format!(">\n>\n> ::: |\n> {line}\n> b\n> :::\n");
    check(
        &[behind_a_loss(&json!([text("a\r"), hard(), text("c")]))],
        &written("a\r\n> c"),
        &[first, cr, (NODE, "/0/1/0/1")],
    )?;
    check(
        &[behind_a_loss(&json!([text("a\r"), comment("line", "x")]))],
        &written("a\r\n> %% x"),
        &[first, cr],
    )?;
    let empty = extension(&json!([]), &json!([text("")]));
    check(
        &[behind_a_loss(&json!([text("a\r"), empty]))],
        &written("a\r"),
        &[first, cr, (NODE, "/0/1/0/1")],
    )?;
    // A backslash at the end of the line keeps the CR.
    check(
        &[behind_a_loss(&json!([text("a\r"), hard()]))],
        &written("a\r\\"),
        &[first],
    )
}
