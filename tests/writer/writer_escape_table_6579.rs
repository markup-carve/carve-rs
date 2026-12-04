//! Parser-linked line openers omitted by the generic block escape contexts.

#[test]
fn line_first_predicates_are_writer_line_triggers() {
    let line = carve::tables::WRITER_LINE_TRIGGERS;
    assert_eq!(line.get(usize::from(b'!')), Some(&1), "block image");
    assert_eq!(line.get(usize::from(b'$')), Some(&1), "display math");
}
