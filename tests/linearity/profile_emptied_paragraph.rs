//! C2-H-201: the text that tells whether a paragraph writes nothing holds no whole cross-reference label. The test counts
//! allocated bytes instead of time.

use super::writer_losses_6350::allocated;
use carve::api::{self, Error, Profile, RenderOptions};

/// The bytes that a render allocates for `block` with `count` references to a heading of `count` letters at its `@`.
fn rendered(block: &str, count: usize) -> Result<usize, Error> {
    let references = "</#h>".repeat(count);
    let source = format!(
        "{{#h}}\n# {}\n\n{}\n",
        "a".repeat(count),
        block.replace('@', &references)
    );
    let mut options = RenderOptions::default();
    options.profile = Profile::Comment;
    let before = allocated();
    api::render(source.as_str(), &options)?;
    Ok(allocated() - before)
}

#[test]
fn many_references_to_a_long_heading() -> Result<(), Error> {
    for block in [
        "[@](javascript:1)",
        "> [@](javascript:1)",
        "- [@](javascript:1)",
        "- a\n\n  [@](javascript:1)",
        "[@]{.x}",
        "- [@]{.x}",
        "- # @",
        "> # @",
    ] {
        let (short, long) = (rendered(block, 2500)?, rendered(block, 5000)?);
        assert!(
            long * 10 <= short * 21,
            "{block}: {short} and {long} bytes for twice the references"
        );
    }
    Ok(())
}
