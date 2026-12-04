//! A later bracket pair gives an inner GFM link precedence over its outer pair.
use carve::api::{self, Carve, ImportFormat, ImportOptions, LossOptions, Options};

fn imported(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn later_brackets_preserve_the_inner_destination() {
    let result = imported("[a [b](/z) [c] d](/l)\n");
    assert_eq!(result, "\\[a [b](/z) \\[c] d](/l)\n");
    assert_eq!(
        api::render(&result, &Options::default()).unwrap(),
        "<p>[a <a href=\"/z\">b</a> [c] d](/l)</p>"
    );
    assert_eq!(imported("[a [b](/z) d](/l)\n"), "\\[a [b](/z) d](/l)\n");
    assert_eq!(
        imported("[x <https://foo.test> [y]](/outer)\n"),
        "[x https://foo.test [y]](/outer)\n"
    );
}
