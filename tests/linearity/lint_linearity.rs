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
fn separator_rows() {
    check("pasted tables", "| a | b |\n|---|---|\n| 1 | 2 |\n\n");
    check("short separator rows", "| a | b |\n|:-|--|\n| 1 | 2 |\n\n");
    check("rows of one table", "|---|---|\n");
    check(
        "comments between the rows",
        "| a |\n%% note\n+ |\n%% note\n|---|\n\n",
    );
}

type Shape = (&'static str, fn(usize) -> String);

/// A row of hyphen cells with one other cell matches the row pattern up to its last cell.
#[test]
fn wide_rows_of_hyphens() {
    let _serial = serial();
    let mut opts = LintOptions::default();
    opts.upgrade = true;
    let shapes: [Shape; 3] = [
        ("hyphen cells and one other cell", |n| {
            format!("| a |\n|{}x|\n", "--|".repeat(n))
        }),
        ("many comments between two rows", |n| {
            format!("| a |\n{}|---|\n", "%% x\n".repeat(n))
        }),
        ("many continuation rows between two rows", |n| {
            format!("| - |\n{}|---|\n", "+ |\n".repeat(n))
        }),
    ];
    for (name, shape) in shapes {
        let run = || -> Vec<f64> {
            let times: Vec<f64> = [2048, 4096, 8192, 16384]
                .iter()
                .map(|&n| time_of(&shape(n), &opts).as_secs_f64())
                .collect();
            times.windows(2).map(|w| w[1] / w[0]).collect()
        };
        let first = run();
        if first.iter().all(|&r| r < LIMIT) {
            continue;
        }
        let second = run();
        assert!(
            second.iter().all(|&r| r < LIMIT),
            "{name}: time ratios per doubling {first:.2?} and {second:.2?}, limit {LIMIT}"
        );
    }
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

/// The CPU time of this thread, which a loaded machine does not stretch; wall time where the system
/// does not report it.
fn cpu_time_of(src: &str, opts: &LintOptions) -> f64 {
    let clock = || {
        let stat = std::fs::read_to_string("/proc/thread-self/schedstat").ok()?;
        stat.split(' ').next()?.parse::<f64>().ok()
    };
    (0..3)
        .map(|_| {
            let (wall, cpu) = (Instant::now(), clock());
            std::hint::black_box(lint(src, opts));
            match (cpu, clock()) {
                (Some(from), Some(to)) if to > from => to - from,
                _ => wall.elapsed().as_secs_f64() * 1e9,
            }
        })
        .fold(f64::INFINITY, f64::min)
}

/// carve-rs#6421: finding the lines of a block must not walk the lines in front of it. The cost of
/// that walk only shows with thousands of blocks, past the sizes that `check` measures.
#[test]
fn many_short_blocks() {
    let _serial = serial();
    let opts = LintOptions::default();
    let time = |blocks: usize| cpu_time_of(&"```\na\n```\n\n".repeat(blocks), &opts);
    let scale = time(16_000) / time(2_000);
    // Eight times the blocks is linear at 8 and quadratic at 64; the walk made it 23.
    assert!(
        scale < 14.0,
        "16,000 blocks took {scale:.1}x the CPU time of 2,000"
    );
}

/// A braced pair looks for the next line that holds its mark. That search must not read every line again for each mark.
#[test]
fn marks_at_line_starts_in_a_braced_pair() {
    let _serial = serial();
    let opts = LintOptions::default();
    let time = |lines: usize| cpu_time_of(&format!("{{*b{}*}}\n", "\\\n*a".repeat(lines)), &opts);
    let scale = time(4_000) / time(500);
    // Eight times the lines is linear at 8 and quadratic at 64.
    assert!(
        scale < 16.0,
        "4,000 lines took {scale:.1}x the CPU time of 500"
    );
}
