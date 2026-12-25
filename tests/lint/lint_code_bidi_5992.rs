//! C2-H-172: lint controls in code payloads, excluding attribute text.

use carve::api::{ByteRange, DiagnosticCode, LintOptions, RecordCode, lint};

fn controls(source: &str) -> Vec<ByteRange> {
    lint(source, &LintOptions::default())
        .expect("lint")
        .diagnostics
        .into_iter()
        .filter(|entry| entry.code == RecordCode::Known(DiagnosticCode::BidiControlInSource))
        .filter_map(|entry| entry.range)
        .collect()
}

#[test]
fn code_payload_ranges_use_source_bytes() {
    assert_eq!(controls("```\n\u{2066}\n```\n"), [ByteRange::new(4, 7)]);
    for source in [
        "> ```rust\r\n> é\u{202e}a\u{2069}\r\n> ```\r\n",
        "- ````\n  \u{202e}a\u{2069}\n",
        "{.example title=\"\u{2066}\"}\n```js \"t\u{2066}\"\n\u{202e}a\u{2069}\n```\n",
    ] {
        let start = source.find('\u{202e}').expect("override");
        assert_eq!(
            controls(source),
            [
                ByteRange::new(start, start + 3),
                ByteRange::new(start + 4, start + 7)
            ]
        );
    }
}

#[test]
fn title_and_non_payload_controls_are_excluded() {
    for source in [
        "```js \"t\u{2066}\"\nbody\n```\n",
        "```js \"t\u{2066}\"",
        "```\n\u{200e}\u{200f}\u{061c}\n```\n",
    ] {
        assert!(controls(source).is_empty());
    }
}

#[test]
fn the_body_ends_before_comments_and_captions() {
    for source in [
        "```\nx\n```\n%% \u{202e}\n^ caption\n",
        "```\nx\n```\n^ [a](url \"\u{2066}\")\n",
    ] {
        assert!(controls(source).is_empty());
    }
    let source = "```\nx\n```\n^ caption \u{2066}\n";
    let at = source.find('\u{2066}').expect("caption");
    assert_eq!(controls(source), [ByteRange::new(at, at + 3)]);
}
