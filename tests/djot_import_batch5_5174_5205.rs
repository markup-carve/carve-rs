//! carve-rs#5174, #5177, #5203, #5204, #5205, #5206: Djot import follows djot.js and carve-js.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options};

fn import(input: &str) -> Result<carve::api::Imported, carve::api::Error> {
    Carve::new().import_from(
        input,
        ImportFormat::Djot,
        &ImportOptions::default(),
        &LossOptions::default(),
    )
}

fn source(input: &str) -> String {
    import(input).unwrap().source
}

#[test]
fn image_alt_drops_quote_pairs_5174() {
    let cases = [
        ("![\"quoted\"](img)\n", "![quoted](img)\n"),
        ("!['q'](i)\n", "![q](i)\n"),
        ("![{\"q\"}](i)\n", "![q](i)\n"),
        ("![\"a 'b' c\"](i)\n", "![a b c](i)\n"),
        ("![_\"e\"_](i)\n", "![e](i)\n"),
        ("![{\"a\" b\"}](img)\n", "![a\" b](img)\n"),
        ("![it's](i)\n", "![it's](i)\n"),
        ("![a\"b](i)\n", "![a\"b](i)\n"),
        ("![\"a](i)\n", "![\"a](i)\n"),
    ];
    for (input, expected) in cases {
        assert_eq!(source(input), expected, "{input:?}");
    }
    let imported = import("![\"quoted\"](img)\n").unwrap();
    assert_eq!(
        Carve::new()
            .render_tree(&imported.tree, &Options::default())
            .unwrap(),
        "<img src=\"img\" alt=\"quoted\">"
    );
}

#[test]
fn quote_pairing_follows_djot_5174() {
    let cases = [
        ("x ['q'](u) y\n", "x [‘q’](u) y\n"),
        ("a -'q' b\n", "a -‘q’ b\n"),
        ("_'q'_ x\n", "/’q’/ x\n"),
        ("{\"a\" b\"}\n", "“a“ b”\n"),
        ("\"{\"a\"}\"\n", "““a””\n"),
    ];
    for (input, expected) in cases {
        assert_eq!(source(input), expected, "{input:?}");
    }
}

#[test]
fn image_alt_drops_escaped_spaces_5206() {
    assert_eq!(source("![x\\ y](u)\n"), "![xy](u)\n");
    assert_eq!(source("![x\\ \\ y](u)\n"), "![xy](u)\n");
    assert_eq!(source("![x\\\ty](u)\n"), "![x\\\ty](u)\n");
}

#[test]
fn reference_keys_follow_djot_5203() {
    assert_eq!(
        source("![\"quoted\"][]\n\n[quoted]: img\n"),
        "![quoted](img)\n"
    );
    assert_eq!(
        source("![\"quoted\"][]\n\n[\"quoted\"]: img\n"),
        "![quoted][]\n"
    );
    assert_eq!(source("[a b]: /x\n\n[link][a\\ b]\n"), "[link](/x)\n");
    assert_eq!(source("[x][a  b]\n\n[a b]: u\n"), "[x](u)\n");
    assert_eq!(source("[x][a b]\n\n[a  b]: u\n"), "[x](u)\n");
    assert_eq!(source("[x][ a b ]\n\n[a b]: u\n"), "[x](u)\n");
}

#[test]
fn escaped_pipe_after_backslashes_stays_in_cell_5177() {
    let imported = import("| a\\\\|b | z |\n|---|---|\n").unwrap();
    assert_eq!(imported.source, "|= a\\\\\\|b |= z |\n");
}

#[test]
fn deep_markers_are_refused_not_aborted_5204() {
    for marker in ["> ", "- "] {
        for count in [1792, 30_000] {
            let input = format!("{}: term\n", marker.repeat(count));
            let err = import(&input).unwrap_err();
            assert_eq!(
                err.category(),
                "import-input-invalid",
                "{marker:?} x{count}"
            );
        }
    }
}

#[test]
fn empty_root_heading_is_reported_5205() {
    for input in ["# {.x}\n", "#\n", "a\n\n#\n\nb\n", "{#i}\n#\n"] {
        let imported = import(input).unwrap();
        let losses: Vec<_> = imported
            .diagnostics
            .iter()
            .filter(|entry| entry.code == "structure-unspellable")
            .collect();
        assert_eq!(losses.len(), 1, "{input:?}: {:?}", imported.diagnostics);
        assert_eq!(
            losses[0].message, "Carve source cannot spell a heading node here",
            "{input:?}"
        );
    }
}
