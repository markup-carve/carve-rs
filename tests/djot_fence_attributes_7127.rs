//! carve#7127: an attribute before a Djot fence closer belongs to the next block.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options};

fn imported(input: &str) -> (String, String) {
    let host = Carve::new();
    let result = host
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let html = host.render_tree(&result.tree, &Options::default()).unwrap();
    (result.source, html)
}

#[test]
fn attribute_before_list_div_closer_reaches_paragraph_after_list() {
    let (source, html) = imported("- ::: w\n\n  {.c}\n  :::\ne.g. text\n");
    assert_eq!(source, "- ::: w\n\n  :::\n\n{.c}\ne.g. text\n");
    assert_eq!(
        html,
        "<ul>\n  <li>\n    <div class=\"w\">\n\n    </div>\n  </li>\n</ul>\n<p class=\"c\">e.g. text</p>"
    );
}

#[test]
fn top_level_and_quoted_fence_closers_keep_the_attribute() {
    assert_eq!(
        imported("::: w\n{.c}\n:::\nA\n").1,
        "<div class=\"w\">\n\n</div>\n<p class=\"c\">A</p>"
    );
    assert_eq!(
        imported("> - ::: w\n>   {.c}\n>   :::\n> A\n").1,
        "<blockquote>\n  <ul>\n    <li>\n      <div class=\"w\">\n\n      </div>\n    </li>\n  </ul>\n  <p class=\"c\">A</p>\n</blockquote>"
    );
}

#[test]
fn real_blank_line_still_detaches_attributes() {
    assert_eq!(imported("{#id}\n\nA\n").1, "<p>A</p>");
    assert_eq!(
        imported("> {.c}\n>\n> A\n").1,
        "<blockquote><p>A</p></blockquote>"
    );
}
