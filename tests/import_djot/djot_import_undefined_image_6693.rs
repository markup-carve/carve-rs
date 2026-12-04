//! Djot import of carve#6693: an image whose reference is not defined. carve-js#5909 (carve-rs#5061)
//! replaced the empty `![]()` reading: the image keeps its source as a reference with no definition.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, WriteOptions};

fn import(source: &str) -> String {
    let carve = Carve::new();
    let imported = carve
        .import_from(
            source,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("the import succeeds");
    // C2-W-011: an image with neither alt nor src reports both codes; carve#7232: an
    // unresolved reference reports its lost element.
    assert!(
        imported
            .diagnostics
            .iter()
            .all(|e| e.channel != "render-loss"
                || [
                    "image-alt-unknown",
                    "image-src-unknown",
                    "structure-unspellable"
                ]
                .contains(&e.code.as_ref())),
        "{source:?}: {:?}",
        imported.diagnostics
    );
    carve
        .write_with_diagnostics(&imported.tree, &WriteOptions::default())
        .expect("the imported tree writes")
        .output
}

#[test]
fn an_image_with_an_undefined_reference_keeps_its_source() {
    let cases = [
        ("![a][r]\n", "![a][r]\n"),
        ("x ![a][r] y\n", "x ![a][r] y\n"),
        ("![a *b*][]\n", "![a b][]\n"),
        ("![a][r]\n\n[r]: /u\n", "![a](/u)\n"),
        ("![a][]\n\n[a]: /u\n", "![a](/u)\n"),
        ("![a](r)\n", "![a](r)\n"),
    ];
    for (source, expected) in cases {
        assert_eq!(import(source), expected, "{source:?}");
    }
}
