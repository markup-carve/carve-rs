//! The incremental parse error keeps its category and source instead of a
//! string (architecture review B3).

use std::error::Error as _;

use carve::api::{
    self, IncrementalParseError, InvalidTextChange, TextChange, parse_snapshot, reparse,
};

fn refusal(source: &str, changes: &[TextChange]) -> IncrementalParseError {
    let snapshot = parse_snapshot(source).unwrap().snapshot;
    reparse(snapshot, changes).unwrap_err()
}

#[test]
fn each_invalid_change_has_its_own_variant() {
    let cases = [
        (
            vec![TextChange::new(0..9, "")],
            InvalidTextChange::OutOfBounds,
        ),
        (
            vec![TextChange::new(1..2, "")],
            InvalidTextChange::SplitsCodePoint,
        ),
        (
            vec![TextChange::new(0..3, ""), TextChange::new(2..4, "")],
            InvalidTextChange::Overlap,
        ),
    ];
    for (changes, expected) in cases {
        let error = refusal("éxy", &changes);
        assert_eq!(error, IncrementalParseError::InvalidChange(expected));
        assert_eq!(error.to_string(), expected.to_string());
        assert!(error.source().is_none());
    }
}

#[test]
fn a_library_refusal_stays_typed_and_is_the_source() {
    let inner = api::Error::ImportLimit;
    let error = IncrementalParseError::from(inner.clone());
    assert_eq!(error, IncrementalParseError::Api(inner.clone()));
    assert_eq!(error.to_string(), inner.to_string());
    let source = error.source().unwrap();
    assert_eq!(source.downcast_ref::<api::Error>(), Some(&inner));
}
