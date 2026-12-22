//! C2-W-161: the authored-source fallback keeps no effective plus form. C2-W-125 case eight: a pending text `^[` before
//! a collapsed caret label stays bare, and the brackets that end it early take the backslash.
use carve::api::{Carve, FormatOptions, ParseOptions, WriteOptions};

#[test]
fn plus_form_below_lazy_lines_is_rewritten() {
    let carve = Carve::new();
    for head in [
        "[^a]: *a \\---->",
        "[^é]: *a \\---->",
        "[^a]: *a \\----> ![b\nc](u)",
        "[^é]: *a \\----> `b\nc`",
    ] {
        let source = format!("{head}\n{{*\n- (*\n\n  - +\nx\n");
        let expected = format!("{head}\n{{*\n- (*\n\n  - x\n");
        for source in [&source, &expected] {
            let written = carve.format(source, &FormatOptions::default()).unwrap();
            assert_eq!(written, expected, "fmt {source:?}");
        }
    }
}

#[test]
fn pending_note_before_a_caret_label_keeps_its_opener() {
    let carve = Carve::new();
    for (source, expected) in [
        ("^[[\\]*^*[^][^][]\n", "^[[]*^*\\[^\\][^][]\n"),
        ("^[*[\\^]{}[]\\[[^][]*\n", "^[*[\\^]{}\\[\\]\\[[^][]*\n"),
        ("^[*[]\\[[^][]*\n", "^[*\\[\\]\\[[^][]*\n"),
        ("^[*\\]*[^][]\n", "^[*\\]*[^][]\n"),
    ] {
        let tree = carve.parse(source, &ParseOptions::default()).unwrap();
        let written = carve
            .write_with_diagnostics(&tree, &WriteOptions::default())
            .unwrap();
        assert_eq!(written.source, expected, "write {source:?}");
        assert!(written.diagnostics.is_empty(), "{:?}", written.diagnostics);
    }
}

#[test]
fn failed_note_repair_reports_the_node_that_is_lost() {
    let carve = Carve::new();
    let tree = carve
        .parse("^[{_\\]_}[^][]\n", &ParseOptions::default())
        .unwrap();
    let written = carve
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    let paths: Vec<_> = written
        .diagnostics
        .iter()
        .map(|d| d.path.as_deref())
        .collect();
    assert_eq!(paths, [Some("/children/0/children/2")]);
}
