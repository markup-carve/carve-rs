//! An attribute line that leaves an inner item ends its paragraph, so no lazy line follows (carve#7398).
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, WriteOptions};

fn imported(source: &str) -> String {
    let carve = Carve::new();
    let tree = carve
        .import_from(
            source,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .tree;
    carve
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap()
        .output
}

#[test]
fn attribute_line_ends_the_lazy_paragraph() {
    for (source, expected) in [
        (
            ": t\n\n  - li\n  {k=v}\n$$\nm\n$$\n",
            ":: t\n: - li\n\n$$\nm\n$$\n",
        ),
        (
            "> : t\n>\n>   - li\n>   {k=v}\n> $$\n> m\n> $$\n",
            "> :: t\n> : - li\n>\n> $$\n> m\n> $$\n",
        ),
        (
            "- a\n\n [^m]: x\n {k=v}\npara\n",
            "- a\n\n[^m]: x\n\npara\n",
        ),
        ("- li\n  {k=v}\npara\n", "- li\n  para\n"),
        ("- a\n  - li\n  {k=v}\npara\n", "- a\n  \\- li\n  para\n"),
    ] {
        assert_eq!(imported(source), expected, "{source:?}");
    }
}
