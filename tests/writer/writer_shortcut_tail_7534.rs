//! C2-W-002: text behind a shortcut reference keeps its backslash (carve#7534, CC-2943 to CC-2947).

use carve::api::{Carve, ParseOptions, RenderOptions, WriteOptions};

const DEFINITION: &str = "\n\n[guide]: /guide\n";

/// The canonical source of `source`, written from its tree.
fn written(source: &str) -> String {
    let carve = Carve::new();
    let tree = carve.parse(source, &ParseOptions::default()).unwrap();
    let result = carve
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    assert!(result.diagnostics.is_empty(), "{source:?}");
    result.source
}

fn html(source: &str) -> String {
    Carve::new()
        .render(source, &RenderOptions::default())
        .unwrap()
}

#[test]
fn text_behind_a_shortcut_reference_keeps_its_backslash() {
    for line in [
        "See the [guide]\\(new in 2.0) first.",
        "[guide]\\(a)",
        "[guide]\\(a",
        "[guide]\\(tm)",
        "![guide]\\(a b) x",
        "*[guide]\\(a)*",
        "[guide]\\(a) and [guide]\\(b)",
        "[guide]\\(\"q\")",
        "[guide]\\[]",
        "[guide]\\[a]",
        "| [guide]\\(a) | b |",
        "| [guide]\\(\"q\") | b |",
        "| [guide]\\[] | b |",
        "| [guide]\\[a] | b |",
        "^[[guide]\\(\"q\")]",
        "[a [guide]\\(\"q\")]{.k}",
    ] {
        let source = format!("{line}{DEFINITION}");
        assert_eq!(written(&source), source);
    }
}

#[test]
fn text_that_reads_on_into_nothing_takes_no_backslash() {
    for (line, canonical) in [
        ("[guide][]\\(a)", "[guide][](a)"),
        ("[guide][guide]\\(a)", "[guide][guide](a)"),
        ("[guide] \\(a)", "[guide] (a)"),
        (
            "| [guide][]\\(a) and [guide]\\(b) | c |",
            "| [guide][](a) and [guide]\\(b) | c |",
        ),
        ("*[guide]\\: x* y", "{*[guide]: x*} y"),
    ] {
        let source = format!("{line}{DEFINITION}");
        let canonical = format!("{canonical}{DEFINITION}");
        assert_eq!(written(&source), canonical);
        assert_eq!(written(&canonical), canonical);
        assert_eq!(html(&canonical), html(&source));
    }
}
