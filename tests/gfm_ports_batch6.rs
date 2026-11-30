//! 0.1 GFM importer assertions, batch 6. Each test names the 0.1 test it ports;
//! the outputs match carve-js main (`import/test/gfm-batch6-port.test.ts`).

use carve::api::{Carve, Entry, ImportFormat, ImportOptions, LossOptions};

fn import(source: &str, strict: bool) -> Result<(String, Vec<Entry>), carve::api::Error> {
    let opts = ImportOptions {
        strict_losses: strict,
        ..ImportOptions::default()
    };
    Carve::new()
        .import_from(source, ImportFormat::Gfm, &opts, &LossOptions::default())
        .map(|imported| (imported.source, imported.diagnostics))
}

fn gfm(source: &str) -> String {
    import(source, false).unwrap().0
}

// Port of tests/a_raw_span_ending_a_line_in_whitespace_is_degraded.rs in Rust 0.1.14 (carve#7088).
#[test]
fn a_raw_span_ending_a_line_in_whitespace_is_trimmed_and_reported() {
    let trimmed = |input: &str| -> Vec<usize> {
        let (_, rows) = import(input, false).unwrap();
        rows.iter()
            .filter(|row| row.code == "raw-span-whitespace-trimmed")
            .map(|row| {
                assert_eq!(row.severity, "warning");
                assert_eq!(row.channel, "render-loss");
                let start = row.range.as_ref().unwrap().start_offset;
                input[..start].matches('\n').count() + 1
            })
            .collect()
    };
    assert_eq!(
        gfm("<a href=\"foo  \nbar\">\n"),
        "`<a href=\"foo\nbar\">`{=html}\n"
    );
    assert_eq!(trimmed("<a href=\"foo  \nbar\">\n"), [1]);
    assert_eq!(trimmed("intro\n\n<a href=\"foo  \nbar\">\n"), [3]);
    assert_eq!(trimmed("<a href=\"foo\t\nbar\">\n"), [1]);
    assert_eq!(trimmed("[a]: /x\n\n<a href=\"foo  \nbar\">\n"), [3]);
    assert_eq!(trimmed("---\nk: v\n---\n<a href=\"foo  \nbar\">\n"), [4]);
    assert!(trimmed("x <a href=\"foo  bar\"> y\n").is_empty());
    assert!(trimmed("x <a href=\"foo\">\n").is_empty());
    assert!(import("<a href=\"foo  \nbar\">\n", true).is_err());
    for i in 0..500 {
        let pad = format!("{}{}", " ".repeat(1 + i % 3), if i % 2 == 0 { "" } else { "\t" });
        let lead = "> ".repeat(i % 3);
        let input = format!("{lead}w{i} <a title=\"t{i}{pad}\n{lead}u{i}\">\n");
        assert_eq!(
            gfm(&input),
            format!("{lead}w{i} `<a title=\"t{i}\n{lead}u{i}\">`{{=html}}\n")
        );
        assert_eq!(trimmed(&input), [1]);
    }
}
