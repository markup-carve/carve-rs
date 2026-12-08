//! A refused change list is a `CarveOptionError` naming `changes`, and the
//! snapshot it was given stays usable (carve-rs#5630).

use carve::api::{
    Error,
    incremental::{TextChange, parse_snapshot, reparse},
};

#[test]
fn each_invalid_change_names_the_changes_argument() {
    let cases = [
        (
            vec![TextChange::new(0..9, "")],
            "text change is out of bounds",
        ),
        (
            vec![TextChange::new(1..2, "")],
            "text change splits a UTF-8 code point",
        ),
        (
            vec![TextChange::new(0..3, ""), TextChange::new(2..4, "")],
            "text changes overlap",
        ),
    ];
    let first = parse_snapshot("éxy").unwrap();
    for (changes, expected) in cases {
        let error = reparse(&first.snapshot, &changes).unwrap_err();
        assert!(
            matches!(&error, Error::Option { option, message, .. } if option == "changes" && message == expected),
            "{error:?}"
        );
        assert_eq!(error.spec_name(), "CarveOptionError");
    }
}

#[test]
fn a_refused_edit_keeps_the_snapshot() {
    let first = parse_snapshot("one\n\ntwo").unwrap();
    assert!(reparse(&first.snapshot, &[TextChange::new(0..99, "")]).is_err());
    let next = reparse(&first.snapshot, &[TextChange::new(0..3, "ONE")]).unwrap();
    assert_eq!(next.snapshot.source(), "ONE\n\ntwo");
    assert_eq!(first.snapshot.source(), "one\n\ntwo");
}
