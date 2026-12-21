//! Joined text loses its line prefix only once, even across node boundaries.

use carve::api::{Carve, Error, TreeReadOptions, WriteOptions, decode_tree};

fn check(
    pieces: &[&str],
    expected: &str,
    lost: &[usize],
) -> Result<(), Box<dyn std::error::Error>> {
    let children = pieces
        .iter()
        .map(serde_json::to_string)
        .map(|value| value.map(|encoded| format!(r#"{{"type":"text","value":{encoded}}}"#)))
        .collect::<Result<Vec<_>, _>>()?
        .join(",");
    let wire = format!(
        r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":[{children}]}}]}}"#
    );
    let tree = decode_tree(&wire, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert_eq!(result.source, expected);
    assert_eq!(result.diagnostics.len(), lost.len(), "{pieces:?}");
    for (entry, index) in result.diagnostics.iter().zip(lost) {
        assert_eq!(entry.code, "field-unspellable");
        assert_eq!(
            entry.path.as_ref(),
            Some(&format!("/children/0/children/{index}/value"))
        );
    }
    Ok(())
}

#[test]
fn report_only_pieces_with_lost_bytes() -> Result<(), Box<dyn std::error::Error>> {
    check(&[" a", " b"], " a b\n", &[0])?;
    check(&[" a", " b\r"], " a b\r\n", &[0, 1])?;
    check(&[" a", " b\r", ""], " a b\r\n", &[0, 1])?;
    check(&[" a", " b\r", " "], " a b\r\n", &[0, 1])?;
    check(&[" a", " b\r \t"], " a b\r\n", &[0, 1])?;
    check(&[" a", " b\r ", "\n"], " a b\r \n\n", &[0, 2])?;
    check(&[" a", " "], " a\n", &[0])?;
    check(&[" ", " b", " c"], "  b c\n", &[0, 1])?;
    check(&["a\n", " b"], "a\n b\n", &[0, 1])?;
    check(&[" a", " b", "c\nd"], " a bc\nd\n", &[0, 2])
}

#[test]
fn a_delimiter_after_cr_preserves_it() -> Result<(), Error> {
    for following in [
        r#"{"type":"hard_break"},{"type":"text","value":"z"}"#,
        r#"{"type":"code","value":"\na"}"#,
    ] {
        let wire = format!(
            r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":[{{"type":"text","value":" a"}},{{"type":"text","value":" b\r"}},{following}]}}]}}"#
        );
        let tree = decode_tree(&wire, &TreeReadOptions::default())?;
        let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
        assert_eq!(result.diagnostics.len(), 1, "{:?}", result.diagnostics);
        assert_eq!(
            result.diagnostics.first().and_then(|d| d.path.as_deref()),
            Some("/children/0/children/0/value")
        );
    }
    Ok(())
}

#[test]
fn the_closing_delimiter_is_not_a_line_ending() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"strong","children":[{"type":"text","value":"a\nb"},{"type":"text","value":"word\r"}]}]}]}"#;
    let tree = decode_tree(wire, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert_eq!(result.source, "*a\nbword\r*\n");
    assert_eq!(result.diagnostics.len(), 1);
    assert_eq!(
        result.diagnostics.first().and_then(|d| d.path.as_deref()),
        Some("/children/0/children/0/children/0/value")
    );
    Ok(())
}

#[test]
fn the_pipe_separator_preserves_a_cell_carriage_return() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[{
        "type":"table","columns":[{"type":"table_column"},{"type":"table_column"}],
        "children":[{"type":"table_body","children":[{"type":"table_row","children":[
            {"type":"table_cell","header":false,"children":[{"type":"cell_paragraph",
                "children":[{"type":"text","value":" a"},{"type":"text","value":"b\r"}]}]},
            {"type":"table_cell","header":false,"children":[{"type":"cell_paragraph",
                "children":[{"type":"code","value":"c"}]}]}
        ]}]}]}]}"#;
    let tree = decode_tree(wire, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert_eq!(result.source, "|  ab\r | `c` |\n");
    assert_eq!(result.diagnostics.len(), 1);
    assert_eq!(
        result.diagnostics.first().and_then(|d| d.path.as_deref()),
        Some("/children/0/children/0/children/0/children/0/children/0/children/0/value")
    );
    Ok(())
}
