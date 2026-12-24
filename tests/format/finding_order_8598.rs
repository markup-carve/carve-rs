//! C2-W-165: `formatWithDiagnostics` lists the parse findings in source order, the losses of the writer after them.

use carve::api::{Carve, FormatOptions, Input};

fn format<'a>(source: impl Into<Input<'a>>) -> Vec<(String, usize)> {
    let result = Carve::new()
        .format_with_diagnostics(source, &FormatOptions::default())
        .unwrap();
    let entries = result.diagnostics.iter();
    entries
        .map(|entry| (entry.code.to_string(), entry.range.unwrap().start_offset))
        .collect()
}

fn found(entries: &[(&str, usize)]) -> Vec<(String, usize)> {
    let entries = entries.iter();
    entries
        .map(|(code, start)| ((*code).to_owned(), *start))
        .collect()
}

#[test]
fn a_document_wide_finding_stands_where_it_starts() {
    let source = "{#x}\na\n\n{#x}\nb\n\n``` php foo=\nx\n```\n";
    assert_eq!(
        format(source),
        found(&[("duplicate-id", 9), ("fence-title-syntax", 24)])
    );
    // The rule covers the format call only.
    let parsed = Carve::new()
        .parse_with_diagnostics(source, &carve::api::ParseOptions::default())
        .unwrap();
    let codes: Vec<_> = parsed.diagnostics.iter().map(|d| d.code.as_str()).collect();
    assert_eq!(codes, ["fence-title-syntax", "duplicate-id"]);
}

/// CC-8716.
#[test]
fn a_writer_loss_follows_the_parse_findings() {
    assert_eq!(
        format("x\r\r\n\n{#x}\na\n\n{#x}\nb\n\n``` php foo=\nx\n```\n"),
        found(&[
            ("duplicate-id", 14),
            ("fence-title-syntax", 29),
            ("field-unspellable", 0),
        ])
    );
}

/// CC-8717.
#[test]
fn two_findings_of_one_fence_are_ordered_by_start() {
    assert_eq!(
        format("``` php foo=\nx\n"),
        found(&[("unclosed-code-fence", 0), ("fence-title-syntax", 8)])
    );
}

#[test]
fn malformed_bytes_and_containers_keep_the_order() {
    let malformed: &[u8] = b"\xff\n\n{#x}\na\n\n{#x}\nb\n\n``` php foo=\nx\n```\n";
    let mut results = vec![format(malformed)];
    for source in [
        "[^a]: n\n\n  {#x}\n  c\n\n{#x}\nb[^a]\n\n``` php foo=\nx\n```\n",
        "> {#x}\n> a\n\n{#x}\nb\n\n> ``` php foo=\n> x\n> ```\n",
        "- {#x}\n  a\n- {#x}\n  b\n\n  ``` php foo=\n  x\n  ```\n",
        "é\n\n{#x}\nä\n\n{#x}\nb\n\n``` php foo=\nx\n```\n",
    ] {
        results.push(format(source));
    }
    for entries in results {
        assert!(entries.len() > 1, "{entries:?}");
        assert!(entries.is_sorted_by_key(|(_, start)| *start), "{entries:?}");
    }
}
