//! The Djot hosted-description boundary is already preserved on Rust main.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options};

#[test]
fn raw_block_then_paragraph_in_a_hosted_description() {
    let input = "- : ``` =html\n    <b>x</b>\n    ```\n\n    p\n";
    let carve = Carve::new();
    let result = carve
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("Djot import succeeds");
    assert_eq!(
        result.source,
        "- :: %%\n  : ```=html\n    <b>x</b>\n    ```\n\n    p\n"
    );
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert_eq!(
        carve.render(&result.source, &Options::default()).unwrap(),
        carve
            .render_tree(&result.tree, &Options::default())
            .unwrap()
    );
}
