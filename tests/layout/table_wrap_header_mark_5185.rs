//! C2-W-067, C2-L-020: a cell that is no header keeps its leading `=` as text, so its
//! recorded continuation fragment stays on its row (carve-rs#5185).
use carve::api::{Carve, WriteOptions};

fn fmt(input: &str) -> String {
    Carve::new()
        .format(input, &WriteOptions::default())
        .unwrap()
}

#[test]
fn a_fragment_after_a_canonicalized_cell_stays_on_its_continuation_row() {
    assert_eq!(fmt("|=aa |\n+ b ||\n"), "| =aa | |\n+ b | |\n");
    assert_eq!(fmt("|=aa | x |\n+ b | y |\n"), "| =aa | x |\n+ b | y |\n");
    assert_eq!(fmt("|= aa |\n+ b ||\n"), "|= aa |= |\n+ b | |\n");
}
