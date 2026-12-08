//! carve-rs#5636: the prepared lint record, the write result and the lint options of C2-T-005.

use carve::api::{self, Carve, FormatOptions, LintOptions, WriteOptions};
use std::sync::Arc;

#[test]
fn prepared_lint_carries_the_parse_record_and_its_suppressed_count() {
    let mut options = LintOptions::default();
    options.includes = Some(api::Includes::new(Arc::new(|_| Err(api::Cause::NotFound))));
    let source = "{{ m.crv }}\n\n".repeat(300);
    let prepared = api::prepare_lint(source.as_str(), &options).expect("prepare lint");
    let mut parse = api::Options::default();
    parse.includes.clone_from(&options.includes);
    let parsed = api::parse_with_diagnostics(source.as_str(), &parse).expect("parse");
    assert!(parsed.suppressed_diagnostics > 0);
    assert_eq!(prepared.diagnostics(), parsed.diagnostics);
    assert_eq!(
        prepared.suppressed_diagnostics(),
        parsed.suppressed_diagnostics
    );
    assert_eq!(
        api::lint(&prepared, &options).expect("lint handle"),
        api::lint(source.as_str(), &options).expect("lint source")
    );
}

#[test]
fn prepared_lint_of_a_short_source_suppresses_nothing() {
    let prepared = api::prepare_lint("# Heading\n", &LintOptions::default()).expect("prepare");
    assert_eq!(prepared.suppressed_diagnostics(), 0);
    assert!(prepared.diagnostics().is_empty());
}

#[test]
fn write_and_format_with_diagnostics_return_the_source() {
    let carve = Carve::new();
    let formatted = carve
        .format_with_diagnostics("*a*\n", &FormatOptions::default())
        .expect("format");
    assert_eq!(formatted.source, "*a*\n");
    let tree = api::parse("*a*\n", &api::Options::default()).expect("parse");
    let written = carve
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("write");
    assert_eq!(written.source, formatted.source);
    assert!(written.diagnostics.is_empty());
    let target = carve
        .write_to("carve", &tree, &WriteOptions::default())
        .expect("write_to");
    assert_eq!(target.output, written.source);
    let back: api::Written = written.clone().into();
    assert_eq!(api::WriteResult::from(back), written);
}

/// `rawHtml` is read by import and render only (`data/options.json`); lint reads the
/// ids of the default render, which escapes raw HTML.
#[test]
fn lint_reads_no_raw_html_anchor() {
    let raw = "```=html\n<a id=\"raw\">x</a>\n```\n\n[x](#raw)\n";
    let found = api::lint(raw, &LintOptions::default()).expect("lint");
    assert!(
        found
            .diagnostics
            .iter()
            .any(|entry| entry.code == "broken-fragment-link"),
        "{found:?}"
    );
}
