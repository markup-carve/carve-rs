//! Round-trip decimal percentages for table columns (C2-H-152, C2-B-212).

use crate::tree_number::plain;

/// A width as a percentage with the fewest digits that read back.
pub(crate) fn percentage_text(width: f64) -> String {
    let percent = width * 100.0;
    plain(shortest_reading_back(percent, width).unwrap_or(percent))
}

fn shortest_reading_back(percent: f64, width: f64) -> Option<f64> {
    let long = format!("{percent:.40e}");
    let (mantissa, exponent) = long.split_once('e')?;
    let digits = mantissa.replace('.', "");
    let exponent: i32 = exponent.parse().ok()?;
    (1..17_u8).find_map(|count| {
        let kept: u64 = digits.get(..=usize::from(count))?.parse().ok()?;
        // Exact ties round up, as in carve-js; `{:.*e}` rounds them to even.
        let rounded = (kept + 5) / 10;
        let value: f64 = format!("{rounded}e{}", exponent + 1 - i32::from(count))
            .parse()
            .ok()?;
        ((value / 100.0).to_bits() == width.to_bits()).then_some(value)
    })
}
