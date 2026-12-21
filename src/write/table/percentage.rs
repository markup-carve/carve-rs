//! Round-trip decimal percentages for table columns.

/// C2-B-212: a width as a percentage with the fewest digits that read back.
pub(super) fn percentage_text(width: f64) -> String {
    for digits in 1..17 {
        let text = plain_decimal(round_to(width * 100.0, digits));
        if text
            .parse::<f64>()
            .is_ok_and(|v| (v / 100.0).to_bits() == width.to_bits())
        {
            return text;
        }
    }
    plain_decimal(width * 100.0)
}

fn round_to(value: f64, digits: usize) -> f64 {
    format!("{value:.*e}", digits.saturating_sub(1))
        .parse()
        .unwrap_or(value)
}

fn plain_decimal(value: f64) -> String {
    let text = format!("{value}");
    text.strip_suffix(".0").map_or(text.clone(), str::to_string)
}
