//! C2-W-088, C2-W-166: the bare text of a link caret behind a text `^[![^[]` reads as an image, so each bracket of that
//! kind takes its backslash, as in the other engines.

use carve::api::{Carve, FormatOptions, RenderOptions};

type Checked = Result<(), Box<dyn std::error::Error>>;

fn check(source: &str, expected: &str) -> Checked {
    let engine = Carve::new();
    let options = FormatOptions::default();
    let written = engine.format_with_diagnostics(source, &options)?;
    assert_eq!(written.source, expected, "{source:?}");
    assert!(written.diagnostics.is_empty(), "{source:?}");
    let again = engine.format_with_diagnostics(expected, &options)?;
    assert_eq!(again.source, expected, "a second format of {source:?}");
    let render = RenderOptions::default();
    let html = |text: &str| engine.render(text, &render);
    assert_eq!(html(source)?, html(expected)?, "{source:?}");
    Ok(())
}

#[test]
fn every_bracket_of_the_reported_kind_is_escaped() -> Checked {
    for (source, expected) in [
        (
            "^[![^[][^][%]![[^] %%](u)\n",
            "^\\[!\\[^\\[][\\^][%]![\\[^\\] %%](u)\n",
        ),
        // A space behind the label, a label with a letter, and an inline link.
        (
            "^[![^[] [^][%]![[^] %%](u)\n",
            "^\\[!\\[^\\[] [\\^][%]![\\[^\\] %%](u)\n",
        ),
        (
            "^[![^[a][^][%]![[^] %%](u)\n",
            "^\\[!\\[^\\[a][\\^][%]![\\[^\\] %%](u)\n",
        ),
        (
            "^[![^[][^](v)![[^] %%](u)\n",
            "^\\[!\\[^\\[][\\^](v)![\\[^\\] %%](u)\n",
        ),
    ] {
        check(source, expected)?;
    }
    Ok(())
}

/// The caret behind a pending note whose text opens another note takes case eight as before.
#[test]
fn a_nested_note_keeps_its_escaped_closer() -> Checked {
    check(
        "^[![b^[][^][%]![[^] %%](u)\n",
        "^[![b^[\\][^][%]![\\[^\\] %%](u)\n",
    )
}

/// Case eight keeps a caret bare behind an escaped closer, a collapsed reference spells its caret through its key, and
/// `![^]` holds no label.
#[test]
fn another_repair_of_the_caret_stays() -> Checked {
    for source in [
        "^[[^\\]![^]\\][^][%]^] %%]\n",
        "^[\\][![^][^]()]\n",
        "^[^[^[\\[[![^][^]{}]\n",
        "^[![^[]\\^[^][]]\n",
        "\\[^][]^[![^]\\^[^]{}![\\[^\\]]()\n",
    ] {
        check(source, source)?;
    }
    Ok(())
}

/// The text `![^` in the label of another `[^` opens no image, so the paragraph keeps its canonical form.
#[test]
fn a_bang_in_a_label_opens_no_image() -> Checked {
    check(
        "^[[^![^][^]()\\^[]{k=\"b\"}\n",
        "\\^\\[\\[\\^!\\[\\^][\\^]()\\^[]{k=b}\n",
    )
}
