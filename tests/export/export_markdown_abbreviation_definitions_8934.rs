//! C2-T-084, carve#8934: the Markdown export leaves out abbreviation definitions (port of carve-js#7085).

use super::export_markdown_list_table_blocked_span_9012::{core, export};
use carve::api::{Carve, ImportFormat, ImportOptions};
use carve::export::{self, ExportOptions};

const DROPPED: &str = "markdown-abbreviation-dropped";

fn lost(source: &str) -> Vec<(String, String)> {
    export(&core(source))
        .diagnostics
        .iter()
        .map(|d| (d.code.to_string(), d.path.clone().unwrap_or_default()))
        .collect()
}

fn dropped(path: &str) -> (String, String) {
    (DROPPED.into(), path.into())
}

#[test]
fn a_used_definition_is_left_out_without_a_loss() {
    let cases = [
        (
            "*[CPU]: central processing unit\n\nCPU\n",
            "<abbr title=\"central processing unit\">CPU</abbr>\n",
        ),
        (
            "CPU\n\n*[CPU]: unit\n\nx\n",
            "<abbr title=\"unit\">CPU</abbr>\n\nx\n",
        ),
        (
            "a[^n]\n\n*[CPU]: unit\n\n[^n]: CPU\n",
            "a[^n]\n\n[^n]: <abbr title=\"unit\">CPU</abbr>\n",
        ),
        (
            "*[CPU]: unit\n\na^[CPU]\n",
            "a[^1]\n\n[^1]: <abbr title=\"unit\">CPU</abbr>\n",
        ),
        (
            "- A\n\n*[A]: one\n\n- b\n",
            "- <abbr title=\"one\">A</abbr>\n\n* b\n",
        ),
    ];
    let mut strict = ExportOptions::default();
    strict.strict_losses = true;
    for (source, output) in cases {
        let result = export::to_markdown(&core(source), &strict).unwrap();
        assert_eq!(result.output, output, "{source}");
        assert!(result.diagnostics.is_empty(), "{source}");
    }
}

#[test]
fn an_unused_definition_is_reported_with_its_range() {
    let tree = core("Hello.\n\n*[CPU]: central processing unit\n");
    let result = export(&tree);
    assert_eq!(result.output, "Hello.\n");
    let [entry] = result.diagnostics.as_slice() else {
        panic!("{:?}", result.diagnostics);
    };
    assert_eq!(entry.code, DROPPED);
    assert_eq!(entry.severity, "warning");
    assert_eq!(entry.channel, "render-loss");
    assert_eq!(entry.path.as_deref(), Some("/children/1"));
    let range = entry.range.as_ref().unwrap();
    assert_eq!((range.start_offset, range.end_offset), (8, 39));
    let mut strict = ExportOptions::default();
    strict.strict_losses = true;
    assert!(export::to_markdown(&tree, &strict).is_err());
}

#[test]
fn only_the_definitions_that_no_use_carries_are_reported() {
    assert_eq!(export(&core("*[CPU]: unit\n")).output, "");
    let cases = [
        ("*[CPU]: unit\n", vec![dropped("/children/0")]),
        ("*[A]: x\n*[A]: y\n\nA\n", vec![dropped("/children/1")]),
        ("*[A]: x\n\n[B]{abbr=x}\n", vec![dropped("/children/0")]),
        (
            "*[A]: one\n\n[A]{abbr=\"other\"}\n",
            vec![dropped("/children/0")],
        ),
        (
            "*[A]: one\n\n*[B]: two\n\n::: x\nA\n:::\n\n*[C]: three\n",
            vec![
                dropped("/children/1"),
                ("markdown-container-flattened".into(), "/children/2".into()),
                dropped("/children/3"),
            ],
        ),
    ];
    for (source, expected) in cases {
        assert_eq!(lost(source), expected, "{source}");
    }
}

#[test]
fn an_explicit_span_around_a_use_carries_the_definition() {
    for (source, output) in [
        ("*[A]: x\n\n[A]{abbr=x}\n", "<abbr title=\"x\">A</abbr>\n"),
        (
            "[*A*]{abbr=x}\n\n*[A]: x\n",
            "<abbr title=\"x\">**A**</abbr>\n",
        ),
        (
            "*[A]: x\n\n[[A](/u)]{abbr=x}\n",
            "<abbr title=\"x\">[A](/u)</abbr>\n",
        ),
        (
            "*[A]: x\n\n[:kbd[A]]{abbr=x}\n",
            "<abbr title=\"x\">A</abbr>\n",
        ),
        // What writes nothing is no more than the term.
        (
            "*[A]: x\n\n[A{%% c %%}]{abbr=x}\n",
            "<abbr title=\"x\">A</abbr>\n",
        ),
        (
            "*[A]: x\n\n[{%% c %%}*{%% d %%}A*[]{#i}]{abbr=x}\n",
            "<abbr title=\"x\">**A**</abbr>\n",
        ),
    ] {
        assert_eq!(export(&core(source)).output, output, "{source}");
        assert_eq!(lost(source), [], "{source}");
    }
    for source in [
        "*[A]: x\n\n[A]{abbr=y}\n",
        "*[A]: x\n\n[the A]{abbr=x}\n",
        "*[A]: x\n\n[A A]{abbr=x}\n",
        // The text of the note leaves the span.
        "*[A]: x\n\n[*^[A]*]{abbr=x}\n",
        // A reference without a definition shows its brackets and label.
        "*[A]: x\n\n[[A][u]]{abbr=x}\n",
        "*[A]: x\n\n[*[A][u]*{%% c %%}]{abbr=x}\n",
        "*[A]: x\n\n[A{%% c %%}A]{abbr=x}\n",
    ] {
        assert_eq!(lost(source), [dropped("/children/0")], "{source}");
    }
}

#[test]
fn the_start_of_the_body_does_not_read_as_frontmatter() {
    let cases = [
        (
            "*[A]: x\n\n***\n\nk: A\n\n***\n",
            "***\n\nk: <abbr title=\"x\">A</abbr>\n\n---\n",
        ),
        ("***\n\nk: b\n\n***\n", "***\n\nk: b\n\n---\n"),
        (
            "*[A]: x\n\n+++\nk = A\n+++\n",
            "\\+++\nk = <abbr title=\"x\">A</abbr>\n+++\n",
        ),
        // Nothing here is frontmatter, so the break keeps its spelling.
        ("***\n\nk b\n\n***\n", "---\n\nk b\n\n---\n"),
        ("***\n\nk: b\n", "---\n\nk: b\n"),
        (
            "---\na: 1\n---\n\n***\n\nk: b\n\n***\n",
            "---\na: 1\n---\n\n---\n\nk: b\n\n---\n",
        ),
    ];
    for (source, expected) in cases {
        let output = export(&core(source)).output;
        assert_eq!(output, expected, "{source}");
        let back = Carve::new()
            .import_document(&output, &ImportOptions::new(ImportFormat::Gfm))
            .unwrap();
        assert!(back.source.contains('k'), "{source}: {}", back.source);
        assert_eq!(
            back.source.starts_with("---\na: 1\n---\n"),
            source.starts_with("---"),
            "{source}: {}",
            back.source
        );
        assert!(!back.source.starts_with("---toml"), "{source}");
    }
}

#[test]
fn a_text_line_behind_a_byte_order_mark_stays_text() {
    let mark = '\u{feff}';
    for (source, expected) in [
        (
            format!("{mark}{mark}\\-\\-\\-\nk: a\n\n***\n"),
            format!("{mark}\\---\nk: a\n\n---\n"),
        ),
        (
            "\u{202a}\\-\\-\\-\nk: a\n\n***\n".into(),
            "\\---\nk: a\n\n---\n".into(),
        ),
    ] {
        let output = export(&core(&source)).output;
        assert_eq!(output, expected, "{source:?}");
        let back = Carve::new()
            .import_document(&output, &ImportOptions::new(ImportFormat::Gfm))
            .unwrap()
            .source;
        assert!(back.contains("k: a") && back.contains("\\-"), "{back}");
    }
}

#[test]
fn a_mark_that_starts_the_text_keeps_the_line_a_paragraph() {
    for (line, written) in [
        ("# A", "&#xFEFF;# <abbr title=\"x\">A</abbr>\n"),
        ("- b", "&#xFEFF;- b\n"),
        ("> b", "&#xFEFF;> b\n"),
        (" # b", "&#xFEFF; # b\n"),
        ("1. b", "&#xFEFF;1. b\n"),
        ("b", "\u{feff}b\n"),
    ] {
        let output = export(&core(&format!("*[A]: x\n\n\u{feff}{line}\n"))).output;
        assert_eq!(output, written);
        let back = Carve::new()
            .import_document(&output, &ImportOptions::new(ImportFormat::Gfm))
            .unwrap()
            .source;
        let html = carve::api::render(&back, &carve::api::RenderOptions::default()).unwrap();
        assert!(html.starts_with("<p>"), "{back:?}: {html}");
    }
}
