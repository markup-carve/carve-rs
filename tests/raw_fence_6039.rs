//! C2-B-105 and C2-B-122 give a glued raw attribute one diagnostic.

use carve::api::{
    ByteRange, DiagnosticChannel, DiagnosticCode, ParseOptions, RecordCode, Severity,
    parse_with_diagnostics,
};

#[test]
fn raw_fallback_suppresses_further_words() {
    for (opener, start, end) in [
        ("```=html{.x} y", 8, 12),
        ("```` =svg{#a} \"title\"", 9, 13),
    ] {
        let run = opener.trim_end_matches(|c| c != '`');
        let source = format!("{opener}\na\n{run}\n");
        let result =
            parse_with_diagnostics(source.as_str(), &ParseOptions::default()).expect("parse");
        let [finding] = result.diagnostics.as_slice() else {
            panic!("{opener}: {:?}", result.diagnostics);
        };
        assert_eq!(
            finding.code,
            RecordCode::Known(DiagnosticCode::FenceOpenerFallback)
        );
        assert_eq!(finding.severity, Severity::Error);
        assert_eq!(finding.channel, DiagnosticChannel::Parse);
        assert_eq!(finding.range, Some(ByteRange::new(start, end)));
    }
}
