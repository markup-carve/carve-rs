//! carve-rs#5202: a GFM reference definition with an empty destination has no native spelling
//! (C2-B-083, C2-W-056), so its references import as inline links.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn import(source: &str) -> String {
    Carve::new()
        .import_from(
            source,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("the import succeeds")
        .source
}

#[test]
fn a_titled_empty_reference_becomes_an_inline_link() {
    assert_eq!(import("[t][r]\n\n[r]: <> \"T\"\n"), "[t]( \"T\")\n");
}

#[test]
fn image_and_collapsed_references_stay_inline() {
    let cases = [
        "![i][r]\n\n[r]: <>\n",
        "[r][]\n\n[r]: <>\n",
        "> [t][r]\n>\n> [r]: <>\n",
    ];
    for case in cases {
        let source = import(case);
        assert!(!source.contains("[r]:"), "{case:?} -> {source:?}");
    }
}
