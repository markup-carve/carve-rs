//! C2-B-218 and C2-W-067: source byte replacement does not move a recorded table wrap.

use carve::api::{Carve, FormatOptions};

#[test]
fn nul_before_a_continuation_keeps_the_fragment_on_its_row() {
    let input = "|\0x|\n+b|\n";
    let expected = "| \u{FFFD}x |\n+ b |\n";
    assert_eq!(
        Carve::new()
            .format(input, &FormatOptions::default())
            .unwrap(),
        expected
    );
}
