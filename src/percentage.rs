//! Round-trip decimal percentages for table columns (C2-H-152, C2-B-212).

use crate::tree_number::plain;

/// A width as a percentage with the fewest digits that read back.
pub(crate) fn percentage_text(width: f64) -> String {
    let percent = width * 100.0;
    let value = short_decimal(percent, width)
        .or_else(|| shortest_decimal(percent, width))
        .unwrap_or(percent);
    plain(value)
}

fn reads_back(percent: f64, width: f64) -> bool {
    (percent / 100.0).to_bits() == width.to_bits()
}

/// A decimal of at most 15 digits that reads back. Two of them are further
/// apart than binary64 values, so it is the only one and has the fewest digits.
fn short_decimal(percent: f64, width: f64) -> Option<f64> {
    let mut scale = 1.0;
    for _ in 0..=12 {
        let scaled = (percent * scale).round();
        if scaled >= 1e15 {
            return None;
        }
        let value = scaled / scale;
        if reads_back(value, width) {
            return Some(value);
        }
        scale *= 10.0;
    }
    None
}

fn shortest_decimal(percent: f64, width: f64) -> Option<f64> {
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
        reads_back(value, width).then_some(value)
    })
}
