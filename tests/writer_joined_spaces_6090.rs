//! Joined text loses its line prefix only once, even across node boundaries.

use carve::api::{Carve, Error, TreeReadOptions, WriteOptions, decode_tree};

fn check(pieces: &[&str], expected: &str, lost: &[usize]) -> Result<(), Error> {
    let children = pieces
        .iter()
        .map(|value| format!(r#"{{"type":"text","value":"{value}"}}"#))
        .collect::<Vec<_>>()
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
fn report_only_pieces_with_lost_bytes() -> Result<(), Error> {
    check(&[" a", " b"], " a b\n", &[0])?;
    check(&[" a", r" b\r"], " a b\r\n", &[0, 1])?;
    check(&[" a", " "], " a\n", &[0])?;
    check(&[" ", " b", " c"], "  b c\n", &[0, 1])?;
    check(&[r"a\n", " b"], "a\n b\n", &[0, 1])?;
    check(&[" a", " b", r"c\nd"], " a bc\nd\n", &[0, 2])
}
