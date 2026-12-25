//! A code span after an unmatched backtick run of another length stays a code
//! span (carve-rs#5079). Outputs match carve-js main.

use crate::written_source::written_as;
use carve::api::{Carve, ImportFormat, ImportOptions};

fn import(source: &str, format: ImportFormat) -> String {
    Carve::new()
        .import_document(source, &ImportOptions::new(format))
        .unwrap()
        .source
}

#[test]
fn a_code_span_after_an_unmatched_run_of_another_length_is_code() {
    let cases = [
        ("`` `a` `b`\n", "`` `a` `b`\n"),
        ("``` `a` `` `b`\n", "``` `a` `` `b`\n"),
        ("``` `` `a` `b` ``c`` `d`\n", "``` `` `a` `b` ``c`` `d`\n"),
        ("> `` `a` `b`\n", "> `` `a` `b`\n"),
        ("- `` `a` `b`\n", "- `` `a` `b`\n"),
        ("# `` `a` `b`\n", "= `` `a` `b`\n"),
        ("*`` `a` `b`*\n", "/`` `a` `b`/\n"),
        ("[`` `a` `b`](u)\n", "[`` `a` `b`](u)\n"),
        ("`` `a`\n`b`\n", "`` `a`\n`b`\n"),
    ];
    for format in [ImportFormat::Gfm, ImportFormat::Markdown] {
        for (input, expected) in cases {
            assert_eq!(import(input, format), expected, "{format:?} {input:?}");
        }
    }
}

#[test]
fn a_table_cell_reads_its_own_code_spans() {
    assert_eq!(
        import(
            "| `` `a` | `b` |\n|---|---|\n| `` `a` `b` | c |\n",
            ImportFormat::Gfm
        ),
        "|= `` `a` |= `b` |\n| `` `a` `b` | c |\n"
    );
}

#[test]
fn an_unmatched_run_in_an_autolink_stays_url_text() {
    let written = import("`` <http://a`b> `a` `b`\n", ImportFormat::Gfm);
    // The run's code span crosses the link in the bare parse, so its kind escapes every run (C2-W-088).
    let expected = "\\`\\` [http://a\\`b](http://a`b) `a` `b`\n";
    assert_eq!(written_as(&written, expected), expected);
}

#[test]
fn a_run_in_a_bare_autolink_keeps_its_destination() {
    let out = import("www.example.com/``x ``` `a` `b`\n", ImportFormat::Gfm);
    assert!(
        out.starts_with("[www.example.com/\\`\\`x](http://www.example.com/``x) "),
        "{out}"
    );
}

#[test]
fn many_unmatched_runs_of_other_lengths_each_leave_a_code_span() {
    let mut runs = String::new();
    for n in 2..=40 {
        runs.push_str(&"`".repeat(n));
        runs.push_str(" `a` ");
    }
    let out = import(&format!("{runs}\n"), ImportFormat::Gfm);
    assert_eq!(out.matches("`a`").count(), 39, "{out}");
}
