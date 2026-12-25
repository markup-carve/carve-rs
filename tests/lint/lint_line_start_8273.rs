//! C2-B-165: the first line starts behind its byte-order mark.

use carve::api::{ByteRange, DiagnosticCode, LintOptions, RecordCode, RuleSetting, lint};

fn closer_options() -> LintOptions {
    let mut options = LintOptions::default();
    options
        .rules
        .insert("fence-closer-indented".into(), RuleSetting::On);
    options
}

fn closer_ranges(source: &str) -> Vec<ByteRange> {
    lint(source, &closer_options())
        .expect("lint")
        .diagnostics
        .into_iter()
        .filter(|entry| entry.code == RecordCode::Known(DiagnosticCode::FenceCloserIndented))
        .filter_map(|entry| entry.range)
        .collect()
}

#[test]
fn aligned_fences_have_the_same_column() {
    for source in [
        "\u{feff}```\nabc\n```\n",
        "\u{feff}> ```rust\r\n> abc\r\n> ```\r\n",
        "\u{feff}",
    ] {
        assert!(
            lint(source, &closer_options())
                .expect("lint")
                .diagnostics
                .is_empty()
        );
    }
}

#[test]
fn a_real_mismatch_keeps_the_original_byte_range() {
    let source = "\u{feff}```\nabc\n   ```\n";
    assert_eq!(closer_ranges(source), [ByteRange::new(14, 17)]);
}
