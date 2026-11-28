//! Djot import of carve#6693: an image whose reference is not defined is `<img>` with no alt and no src,
//! as djot.js writes it, which imports as an image with neither (carve#6975).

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
    // C2-W-011: an image with neither alt nor src reports both codes, and nothing else is lost.
    assert!(
        imported
            .diagnostics
            .iter()
            .all(|e| e.channel != "render-loss"
                || ["image-alt-unknown", "image-src-unknown"].contains(&e.code.as_ref())),
        "{source:?}: {:?}",
        imported.diagnostics
    );
    carve
        .write_with_diagnostics(&imported.tree, &WriteOptions::default())
        .expect("the imported tree writes")
        .output
}

#[test]
fn an_image_with_an_undefined_reference_has_no_alt_and_no_src() {
    let cases = [
        ("![a][r]\n", "![]()\n"),
        ("x ![a][r] y\n", "x ![]() y\n"),
        ("![a *b*][]\n", "![]()\n"),
        ("![a][r]\n\n[r]: /u\n", "![a](/u)\n"),
        ("![a][]\n\n[a]: /u\n", "![a](/u)\n"),
        ("![a](r)\n", "![a](r)\n"),
    ];
    for (source, expected) in cases {
        assert_eq!(import(source), expected, "{source:?}");
    }
}
