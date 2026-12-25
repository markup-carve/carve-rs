//! C2-H-024, C2-A-039: a cross-reference takes the first node of a duplicate id in document order.
use carve::api::{Carve, Error, RenderOptions, TreeReadOptions, decode_tree};
use carve::export::{ExportOptions, to_plain_text};

fn check(source: &str, link: &str) -> Result<(), Error> {
    let html = Carve::new().render(source, &RenderOptions::default())?;
    let expected = format!(r##"<a href="#a">{link}</a>"##);
    assert!(html.contains(&expected), "{source}\n{html}");
    Ok(())
}

#[test]
fn a_heading_in_an_earlier_definition_wins() -> Result<(), Error> {
    check(
        "[^n]: {#a}\n  # First\n\n{#a}\n# Second\n\n[^n] </#a>\n",
        "First",
    )?;
    // The definition stands behind the heading of the body.
    check(
        "{#a}\n# First\n\n[^n] </#a>\n\n[^n]: {#a}\n  # Second\n",
        "First",
    )?;
    // The later definition holds the first note.
    check(
        "[^m]: {#a}\n  # First\n\n[^n]: {#a}\n  # Second\n\n[^n] [^m] </#a>\n",
        "First",
    )
}

#[test]
fn a_caption_in_an_earlier_definition_wins() -> Result<(), Error> {
    check(
        "[^n]: x\n\n  {#a}\n  | b |\n  ^ T #: One\n\n{#a}\n| c |\n^ U #: Two\n\n[^n] </#a>\n",
        "T 1",
    )
}

#[test]
fn an_unused_definition_is_no_target() -> Result<(), Error> {
    check(
        "[^n]: {#a}\n  # First\n\n{#a}\n# Second\n\n</#a>\n",
        "Second",
    )
}

#[test]
fn a_heading_without_attributes_keeps_its_place() -> Result<(), Box<dyn std::error::Error>> {
    let wire = r##"{"type":"document","astVersion":"3.0","stages":["includeExpansion","referenceResolution","tableAlignment"],"children":[
        {"type":"heading","level":1,"generatedId":"A","children":[{"type":"text","value":"First"}]},
        {"type":"heading","level":1,"generatedId":"A","attrs":{"classes":["c"]},"children":[{"type":"text","value":"Second"}]},
        {"type":"paragraph","children":[{"type":"text","value":"See "},{"type":"xref","href":"#A","key":"A","namespace":"heading"}]}]}"##;
    let tree = decode_tree(wire, &TreeReadOptions::default())?;
    let text = to_plain_text(&tree, &ExportOptions::default())?;
    assert!(text.output.contains("See First"), "{}", text.output);
    Ok(())
}
