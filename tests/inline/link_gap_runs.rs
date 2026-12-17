//! carve-rs#4547: `link-gap-before-destination` takes the catalog row's matches left to right without
//! overlap (C2-I-069, C2-T-019), so a finding starts at the first `[` of a run.

use carve::lint::{LintOptions, lint};

fn ranges(src: &str) -> Vec<(u32, u32)> {
    lint(src, &LintOptions::default())
        .iter()
        .filter(|d| d.code == "link-gap-before-destination")
        .filter_map(|d| d.pos.map(|pos| (pos.start_offset, pos.end_offset)))
        .collect()
}

#[test]
fn a_finding_starts_at_the_first_bracket_of_its_match() {
    for (src, expected) in [
        ("[[a] (/)\n", vec![(0, 8)]),
        ("[[[a] (/)\n", vec![(0, 9)]),
        ("[b[a] (/)\n", vec![(0, 9)]),
        ("[a [b] (/)\n", vec![(0, 10)]),
        ("[[a] (/ [b] (#)\n", vec![(0, 15)]),
        ("\\[[a] (/)\n", vec![(2, 9)]),
        ("p [a] (/) [b] (#)\n", vec![(2, 9), (10, 17)]),
        ("[a] ( ) [b] (#)\n", vec![(8, 15)]),
        ("[a]\t(/)\n", vec![(0, 7)]),
        ("[a] (/\n", vec![]),
    ] {
        assert_eq!(ranges(src), expected, "{src:?}");
    }
}

#[test]
fn a_long_bracket_run_reports_once_from_its_start() {
    let src = format!("{}a] (/)\n", "[".repeat(50_000));
    assert_eq!(ranges(&src), vec![(0, 50_006)]);
}
