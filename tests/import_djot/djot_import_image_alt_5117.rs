//! carve-rs#5117: the image alt keeps authored punctuation.
use carve::api::{Carve, ImportFormat, ImportOptions, RenderOptions};

#[test]
fn image_alt_keeps_dashes_and_ellipsis() {
    let host = Carve::new();
    let result = host
        .import_document(
            "![a -- b...](x.png)\n",
            &ImportOptions::new(ImportFormat::Djot),
        )
        .unwrap();
    assert_eq!(result.source, "![a -- b...](x.png)\n");
    assert_eq!(
        host.render_tree(&result.tree, &RenderOptions::default())
            .unwrap(),
        "<img src=\"x.png\" alt=\"a -- b...\">"
    );
}
