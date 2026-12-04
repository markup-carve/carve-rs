//! carve-rs#5120: rejected Djot attributes retain inner literal braces.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options};

#[test]
fn rejected_attribute_run_keeps_its_inner_brace() {
    let host = Carve::new();
    let result = host
        .import_from(
            "[t]{k=\"{\"\"}\n",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    assert_eq!(result.source, "[t]{k=“{””\n");
    assert_eq!(
        host.render_tree(&result.tree, &Options::default()).unwrap(),
        "<p>[t]{k=“{””</p>"
    );
}
