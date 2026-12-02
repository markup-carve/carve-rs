//! carve#7127, as carve#7402 rules it: an attribute before a Djot fence closer stays in
//! the closed container and is dropped with an `import-attribute-dropped` loss.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options};

fn imported(input: &str) -> (String, String, usize) {
    let host = Carve::new();
    let result = host
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    let dropped = result
        .diagnostics
        .iter()
        .filter(|d| {
            d.code == "import-attribute-dropped"
                && d.foreign_type.as_deref() == Some("block_attributes")
        })
        .count();
    assert_eq!(
        dropped,
        result.diagnostics.len(),
        "{:?}",
        result.diagnostics
    );
    let html = host.render_tree(&result.tree, &Options::default()).unwrap();
    (result.source, html, dropped)
}

#[test]
fn attribute_before_list_div_closer_stays_in_the_div() {
    let (source, html, dropped) = imported("- ::: w\n\n  {.c}\n  :::\ne.g. text\n");
    assert_eq!(source, "- ::: w\n\n  :::\n\ne.g. text\n");
    assert_eq!(
        html,
        "<ul>\n  <li>\n    <div class=\"w\">\n\n    </div>\n  </li>\n</ul>\n<p>e.g. text</p>"
    );
    assert_eq!(dropped, 1);
}

#[test]
fn top_level_and_quoted_fence_closers_drop_the_attribute() {
    let (_, html, dropped) = imported("::: w\n{.c}\n:::\nA\n");
    assert_eq!(html, "<div class=\"w\">\n\n</div>\n<p>A</p>");
    assert_eq!(dropped, 1);
    let (_, html, dropped) = imported("> - ::: w\n>   {.c}\n>   :::\n> A\n");
    assert_eq!(
        html,
        "<blockquote>\n  <ul>\n    <li>\n      <div class=\"w\">\n\n      </div>\n    </li>\n  </ul>\n  <p>A</p>\n</blockquote>"
    );
    assert_eq!(dropped, 1);
}

#[test]
fn real_blank_line_still_detaches_attributes() {
    assert_eq!(imported("{#id}\n\nA\n").1, "<p>A</p>");
    assert_eq!(
        imported("> {.c}\n>\n> A\n").1,
        "<blockquote><p>A</p></blockquote>"
    );
}
