//! Lint time linear in the input (carve-rs#4359): the shapes are repeated at
//! n, 2n, 4n and 8n, and each doubling may take at most 2.6 times as long.

use crate::serial;
use carve::lint::{LintOptions, lint};
use std::time::{Duration, Instant};

const LIMIT: f64 = 2.6;
const FLOOR: Duration = Duration::from_millis(4);

fn time_of(src: &str, opts: &LintOptions) -> Duration {
    (0..5)
        .map(|_| {
            let t = Instant::now();
            std::hint::black_box(lint(src, opts));
            t.elapsed()
        })
        .min()
        .unwrap_or_default()
}

fn ratios(unit: &str, opts: &LintOptions) -> Vec<f64> {
    let mut base = 1;
    // At tiny sizes the fixed call setup dominates and makes adjacent ratios
    // unstable; measure the scaling region the issue describes.
    while (unit.len() * base < 2048 || time_of(&unit.repeat(base), opts) < FLOOR) && base < 1 << 12
    {
        base *= 2;
    }
    let times: Vec<f64> = [1, 2, 4, 8]
        .iter()
        .map(|k| time_of(&unit.repeat(base * k), opts).as_secs_f64())
        .collect();
    times.windows(2).map(|w| w[1] / w[0]).collect()
}

fn check(name: &str, unit: &str) {
    let _serial = serial();
    let opts = {
        let mut value = LintOptions::default();
        value.platforms = vec![carve::api::Platform::Github];
        value
    };
    // A loaded machine can slow one run down: a shape fails only when two
    // measurements in a row exceed the limit.
    let first = ratios(unit, &opts);
    if first.iter().all(|&r| r < LIMIT) {
        return;
    }
    let second = ratios(unit, &opts);
    assert!(
        second.iter().all(|&r| r < LIMIT),
        "{name}: time ratios per doubling {first:.2?} and {second:.2?}, limit {LIMIT}"
    );
}

#[test]
fn mixed_document() {
    check(
        "mixed",
        "- [ ] task one with *strong* text\n- [x] done item\n\nA paragraph with :wiki[Page] and a [link](https://x.y) and more words here.\n\n{{ part.crv }}\n\n> quote [ ] text\n\n",
    );
}

#[test]
fn quotes_with_findings() {
    check("quotes", "> quote [ ] text\n\n");
}

#[test]
fn include_lines() {
    check("includes", "{{ part.crv }}\n\n");
}

#[test]
fn ordered_list_warnings() {
    check("ordered list", " 9. a\n10. b\n\n");
}

#[test]
fn control_comments() {
    check(
        "controls",
        "%% carve-lint-disable-next-line blank-reference-label\nText [ ] here.\n\n",
    );
}

#[test]
fn captions_next_to_tables() {
    check("captions", "Table: numbers\n| a | b |\n\n");
}

#[test]
fn footnotes() {
    check("footnotes", "Text[^n].\n\n[^n]: note\n  - one\n- x\n\n");
}

#[test]
fn bracket_runs() {
    check("open brackets", "[");
    check("brackets before one gap", "[[[[a] ( ");
    check("gaps without a closing parenthesis", "[a] (");
    check("blank destinations", "[a] (    ");
    check("labels sharing a destination", "[[a] (x) ");
    check("destinations spanning labels", "[[a] (x [b] ");
}

/// carve#7696: an unmatched quoted attribute candidate reads to the line end, so one line of
/// `{"a` or `{"}` must not rescan the rest of the line from every brace.
#[test]
fn unmatched_quoted_attribute_candidates_on_one_line() {
    for unit in ["{\"a", "{\"}"] {
        check(unit, unit);
        let _serial = serial();
        let opts = LintOptions::default();
        let line = |bytes: usize| format!("x {}\n", unit.repeat(bytes / unit.len()));
        let scale = || {
            let small = time_of(&line(8 * 1024), &opts).as_secs_f64();
            let large = time_of(&line(64 * 1024), &opts).as_secs_f64();
            large / small.max(1e-9)
        };
        // Eight times the line is linear at 8 and quadratic at 64.
        let first = scale();
        if first < 16.0 {
            continue;
        }
        let second = scale();
        assert!(
            second < 16.0,
            "{unit}: a 64 KiB line took {first:.1}x and {second:.1}x an 8 KiB line"
        );
    }
}

/// carve-rs#6421: finding the lines of a block must not walk the lines in front of it. The cost of
/// that walk only shows with thousands of blocks, past the sizes that `check` measures.
#[test]
fn many_short_blocks() {
    let _serial = serial();
    let opts = LintOptions::default();
    for unit in ["```\na\n```\n\n", "> quote [ ] text\n\n"] {
        let scale = || {
            let small = time_of(&unit.repeat(4_000), &opts).as_secs_f64();
            let large = time_of(&unit.repeat(32_000), &opts).as_secs_f64();
            large / small.max(1e-9)
        };
        // Eight times the blocks is linear at 8 and quadratic at 64.
        let first = scale();
        if first < 14.0 {
            continue;
        }
        let second = scale();
        assert!(
            second < 14.0,
            "{unit:?}: 32,000 blocks took {first:.1}x and {second:.1}x as long as 4,000"
        );
    }
}
