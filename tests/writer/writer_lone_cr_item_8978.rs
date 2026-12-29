//! C2-W-016: an item that holds only a CR is written as its bare marker, which the parse reads as text with the lines
//! behind it (carve#8978). Those lines keep their spelling, and only the CR is lost.
use crate::tree_losses::NODE;
use carve::api::{Carve, Error, FormatOptions};

fn check(source: &str, written: &str, lost: &[&str]) -> Result<(), Error> {
    let formatted = Carve::new().format_with_diagnostics(source, &FormatOptions::default())?;
    let found: Vec<_> = formatted
        .diagnostics
        .iter()
        .map(|loss| (loss.code.to_string(), loss.path.clone().unwrap_or_default()))
        .collect();
    let lost: Vec<_> = lost
        .iter()
        .map(|path| (NODE.to_string(), path.replace('/', "/children/")))
        .collect();
    assert_eq!(
        (formatted.source.as_str(), found),
        (written, lost),
        "{source:?}"
    );
    Ok(())
}

#[test]
fn the_text_of_a_later_item_gets_no_escape() -> Result<(), Error> {
    for (source, written) in [
        ("- \r\r\n- }", "- \r\n- }\n"),
        ("- \r\r\n- {\n", "- \r\n- {\n"),
        ("1. \r\r\n2. }\n", "1. \r\n2. }\n"),
        ("- \r\r\n- a\n- }\n", "- \r\n- a\n- }\n"),
        ("- \r\r\n- }\n  }\n", "- \r\n- }\n  }\n"),
    ] {
        check(source, written, &["/0/0/0/0"])?;
    }
    check(
        "- \r\r\n- \r\r\n- }\n",
        "- \r\n- \r\n- }\n",
        &["/0/0/0/0", "/0/1/0/0"],
    )?;
    check("> - \r\r\n> - }\n", "> - \r\n> - }\n", &["/0/0/0/0/0"])
}

/// Behind its own marker the line opens a block, so the escape stays.
#[test]
fn an_opener_behind_the_marker_keeps_its_escape() -> Result<(), Error> {
    for text in ["\\# a", "\\- b", "1\\. x", "\\> q", "\\| a |", "\\[x] t"] {
        let written = format!("- \r\n- {text}\n");
        check(&format!("- \r\r\n- {text}\n"), &written, &["/0/0/0/0"])?;
    }
    Ok(())
}

/// A paragraph that goes on below its CR leaves the marker in place.
#[test]
fn a_paragraph_below_the_cr_changes_nothing() -> Result<(), Error> {
    check(
        "- \r\r\np\n- {a}\n",
        "- \r\n  p\n- \\{a}\n",
        &["/0/0/0/0", "/0/1/0/0"],
    )
}

/// Inline markup the bare text would lose, or gain across two items, keeps its escape: the item is text either way, and
/// its content stays.
#[test]
fn inline_markup_that_reads_otherwise_as_text_keeps_its_escape() -> Result<(), Error> {
    check("- \r\r\n- \\{#a}\n", "- \r\n- \\{#a}\n", &["/0/0/0/0"])?;
    for (source, written) in [
        ("- \r\r\n- `a\n- b`\n", "- \r\n- \\`a\n- b`\n"),
        ("- \r\r\n- a\n- `b\n- c`\n", "- \r\n- a\n- \\`b\n- c`\n"),
    ] {
        let formatted = Carve::new().format_with_diagnostics(source, &FormatOptions::default())?;
        assert_eq!(formatted.source, written, "{source:?}");
    }
    for text in [
        r"\} [a\](u)](v)",
        r"\} [x \[a](u)",
        r"\} #a\_b",
        r"\} @m\_*",
    ] {
        let source = format!("- \r\r\n- {text}\n");
        let formatted = Carve::new().format_with_diagnostics(&source, &FormatOptions::default())?;
        assert_eq!(formatted.source, format!("- \r\n- {text}\n"));
    }
    check("- \r\r\n- } *a*\n", "- \r\n- } *a*\n", &["/0/0/0/0"])
}
