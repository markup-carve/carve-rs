//! fmt time linear in the input: the shapes are repeated at n, 2n, 4n and 8n,
//! and each doubling may take at most 2.6 times as long, as in `linearity.rs`.

use crate::serial;
use carve::api::{Carve, FormatOptions};
use std::time::{Duration, Instant};

const LIMIT: f64 = 2.6;
const FLOOR: Duration = Duration::from_millis(4);

fn time_of(carve: &Carve, src: &str) -> Duration {
    let opts = FormatOptions::default();
    (0..5)
        .map(|_| {
            let t = Instant::now();
            let _ = std::hint::black_box(carve.format_with_diagnostics(src, &opts));
            t.elapsed()
        })
        .min()
        .unwrap_or_default()
}

fn ratios(carve: &Carve, unit: &str) -> Vec<f64> {
    let mut base = 1;
    while time_of(carve, &unit.repeat(base)) < FLOOR && base < 1 << 14 {
        base *= 2;
    }
    let times: Vec<f64> = [1, 2, 4, 8]
        .iter()
        .map(|k| time_of(carve, &unit.repeat(base * k)).as_secs_f64())
        .collect();
    times.windows(2).map(|w| w[1] / w[0]).collect()
}

/// A run of comment lines is one group; the group end and the sibling loop
/// used to walk the whole run again for every comment.
#[test]
fn comment_lines() {
    let _serial = serial();
    let carve = Carve::new();
    let first = ratios(&carve, "%%\n");
    if first.iter().all(|&r| r < LIMIT) {
        return;
    }
    let second = ratios(&carve, "%%\n");
    assert!(
        second.iter().all(|&r| r < LIMIT),
        "comment lines: time ratios per doubling {first:.2?} and {second:.2?}, limit {LIMIT}"
    );
}

fn ratios_with_tail(carve: &Carve, unit: &str, tail: &str) -> Vec<f64> {
    let doc = |n: usize| format!("{}\n\n{tail}", unit.repeat(n));
    let mut base = 1;
    while time_of(carve, &doc(base)) < FLOOR && base < 1 << 14 {
        base *= 2;
    }
    let times: Vec<f64> = [1, 2, 4, 8]
        .iter()
        .map(|k| time_of(carve, &doc(base * k)).as_secs_f64())
        .collect();
    times.windows(2).map(|w| w[1] / w[0]).collect()
}

fn assert_linear(carve: &Carve, name: &str, unit: &str, tail: &str) {
    let _serial = serial();
    let first = ratios_with_tail(carve, unit, tail);
    if first.iter().all(|&r| r < LIMIT) {
        return;
    }
    let second = ratios_with_tail(carve, unit, tail);
    assert!(
        second.iter().all(|&r| r < LIMIT),
        "{name}: time ratios per doubling {first:.2?} and {second:.2?}, limit {LIMIT}"
    );
}

/// The escape prune searched the paragraph for every verbatim reference, and
/// walked its siblings from the front for every `\*`.
#[test]
fn bracket_runs_and_references() {
    let carve = Carve::new();
    assert_linear(&carve, "bracket pairs", "[x]", "");
    assert_linear(&carve, "reference links", "[x][y] ", "");
    assert_linear(&carve, "escaped references", "[a\\*] ", "[a\\*]: /u\n");
}

/// carve-rs#4849: every node of a paragraph of inline notes searched all the escapes of the round.
#[test]
fn inline_notes_with_escaped_brackets() {
    let carve = Carve::new();
    assert_linear(&carve, "inline notes", "^[a{^\\[]]\n", "");
}
