//! A wrapper without source delimiters exposes its content to a surrounding pair.

use carve::api::{Carve, Error, TreeReadOptions, WriteOptions, decode_tree};

fn check(nodes: &str, expected: &str, losses: usize) -> Result<(), Error> {
    let source = format!(
        r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":[{nodes}]}}]}}"#
    );
    let tree = decode_tree(&source, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert_eq!(result.source, expected);
    assert_eq!(result.diagnostics.len(), losses, "{:?}", result.diagnostics);
    assert!(
        result
            .diagnostics
            .iter()
            .all(|d| d.code.to_string() == "structure-unspellable")
    );
    Ok(())
}

#[test]
fn the_break_before_a_closing_star_needs_braces() -> Result<(), Error> {
    check(
        r#"{"type":"text","value":"a\\"},{"type":"strong","children":[{"type":"text","value":"c"},{"type":"small_caps","children":[{"type":"soft_break"}]}]}"#,
        "a\\\\{*c\n*}\n",
        1,
    )
}

#[test]
fn nesting_exposes_a_leading_space_to_emphasis() -> Result<(), Error> {
    check(
        r#"{"type":"emphasis","children":[{"type":"small_caps","children":[{"type":"small_caps","children":[{"type":"text","value":" word"}]}]}]}"#,
        "{/ word/}\n",
        2,
    )
}
