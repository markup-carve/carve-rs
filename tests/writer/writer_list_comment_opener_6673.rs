//! C2-W-155: the last substantive block of a list decides whether it takes a lazy line.

use carve::api::{Carve, FormatOptions};

#[test]
fn typed_opener_after_a_list_ending_in_a_comment_keeps_the_list_outdented() {
    let input = " . q\n\n%% x\n ---toml\n";
    let expected = " . q\n\n   %% x\n\n ---toml\n";
    assert_eq!(
        Carve::new()
            .format(input, &FormatOptions::default())
            .unwrap(),
        expected
    );
}
