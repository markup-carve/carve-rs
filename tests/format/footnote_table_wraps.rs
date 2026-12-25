//! C2-L-042: a row starting left of the first row retains its own cell wraps.

use carve::api::{Carve, FormatOptions};

#[test]
fn inner_separator_at_the_opening_column_is_not_the_row_start() -> Result<(), carve::api::Error> {
    let writer = Carve::new();
    let options = FormatOptions::default();
    for label in ["n", "abc", "longer"] {
        let input = format!("[^{label}]: |= A |= B |\n  | 1 | 2 |\n  + a | b |\n\n[^{label}]\n");
        assert_eq!(writer.format(&input, &options)?, input);
    }
    Ok(())
}
