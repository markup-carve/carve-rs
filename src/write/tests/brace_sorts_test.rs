//! carve#8709: literal braces of several sorts before and behind a strong (C2-W-088).

use super::same_text::{assert_same_text, bare};
use super::*;
use crate::api::{Carve, ImportFormat, ImportOptions};

fn import(html: &str) -> Result<(String, usize), Box<dyn std::error::Error>> {
    let before = REPAIR_PARSES.with(std::cell::Cell::get);
    let out = Carve::new().import_document(html, &ImportOptions::new(ImportFormat::Html))?;
    Ok((
        out.source,
        REPAIR_PARSES.with(std::cell::Cell::get) - before,
    ))
}

#[test]
fn braces_of_several_sorts_keep_their_text() -> Result<(), Box<dyn std::error::Error>> {
    let highlight = |count: usize| "{=x ".repeat(count);
    let raised = |count: usize| "{^a ".repeat(count);
    let cases = [
        (
            format!(
                "<mark>{{=x {{t {{t {}<b>a</b> {}z</mark>",
                highlight(6),
                highlight(3)
            ),
            r"{=\{=x {t \{t \{=x \{=x \{=x \{=x \{=x \{=x *a* \{=x \{=x \{=x z=}
",
        ),
        (
            format!(
                "<p><mark>{}<sup>a</sup> {}{}{}z</mark></p>",
                highlight(6),
                highlight(3),
                raised(2),
                highlight(6)
            ),
            r"{=\{=x \{=x \{=x \{=x \{=x \{=x {^a^} \{=x \{=x \{=x {^a \{^a \{=x \{=x \{=x \{=x \{=x \{=x z=}
",
        ),
        (
            format!(
                "<blockquote><p><mark>{{=x {{_u {{=x {}{}z</mark></p><p><sup>{}{{=x {}z</sup></p></blockquote>",
                raised(2),
                highlight(9),
                raised(7),
                raised(6)
            ),
            r"> {=\{=x {_u \{=x {^a \{^a \{=x \{=x \{=x \{=x \{=x \{=x \{=x \{=x \{=x z=}
>
> {^\{^a \{^a \{^a \{^a \{^a \{^a \{^a \{=x \{^a \{^a \{^a \{^a \{^a \{^a z^}
",
        ),
        // Two paragraphs of one kind.
        (
            format!(
                "<p><sup>{}{}{}z</sup></p>",
                raised(3),
                highlight(2),
                raised(7)
            ),
            r"{^\{^a \{^a \{^a {=x \{=x \{^a \{^a \{^a \{^a \{^a \{^a \{^a z^}
",
        ),
    ];
    for (html, written) in cases {
        assert_same_text(&import(&html)?.0, written);
    }
    Ok(())
}

/// The parses do not grow with the braces.
#[test]
fn sorts_by_turns_take_a_few_rescue_rounds() -> Result<(), Box<dyn std::error::Error>> {
    let blocks = |count: usize| {
        let block = format!("{}{}", "{=x ".repeat(5), "{^a ".repeat(5));
        import(&format!("<p><mark>{}z</mark></p>", block.repeat(count)))
    };
    let (_, few) = blocks(4)?;
    let (source, many) = blocks(16)?;
    assert!(few < 30, "{few} read-back parses");
    assert!(many <= few + 8, "{few} parses, then {many}");
    assert_eq!(bare(&source).matches("{=x").count(), 80);
    Ok(())
}
