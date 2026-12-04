//! carve-rs#5117: the image alt keeps authored punctuation.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options};

#[test]
fn image_alt_keeps_dashes_and_ellipsis() {
    let host = Carve::new();
    let result = host
        .import_from(
            "![a -- b...](x.png)\n",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    assert_eq!(result.source, "![a -- b...](x.png)\n");
    assert_eq!(
        host.render_tree(&result.tree, &Options::default()).unwrap(),
        "<img src=\"x.png\" alt=\"a -- b...\">"
    );
}
