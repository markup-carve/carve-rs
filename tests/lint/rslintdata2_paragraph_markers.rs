//! List markers below an open term or a paragraph in a div (C2-B-015, C2-B-022,
//! C2-B-024, C2-B-069, C2-B-075): the item's and description's columns decide
//! whether a marker opens a nested list or stays text of the open leaf.

use carve::lint::{LintOptions, lint};

#[test]
fn list_marker_between_item_and_description_columns_opens_a_nested_list() {
    let html = carve::render(
        "a. :: key [link](u)\n      :term\n  a. $$x$$\n",
        &carve::RenderOptions::default(),
    );
    assert_eq!(
        html,
        "<ol type=\"a\">\n  <li>\n    <dl>\n      <dt>key <a href=\"u\">link</a>\n:term</dt>\n    </dl>\n    <ol type=\"a\">\n      <li>$$x$$</li>\n    </ol>\n  </li>\n</ol>"
    );
}

#[test]
fn sibling_marker_still_ends_the_term() {
    let html = carve::render("a. :: key\nb. next\n", &carve::RenderOptions::default());
    assert_eq!(
        html,
        "<ol type=\"a\">\n  <li>\n    <dl>\n      <dt>key</dt>\n    </dl>\n  </li>\n  <li>next</li>\n</ol>"
    );
}

#[test]
fn nested_marker_in_a_div_in_an_item_is_a_lazy_line() {
    let source = "[^n]: * :::\n         [^n]: [^n]: word [ ]\n       1. text # x\n          + x | y |\n\n              ^ x\n+ x |\n \n:: more text [link](u)\n\n## H #\n";
    let found: Vec<_> = lint(source, &LintOptions::default())
        .into_iter()
        .filter(|finding| finding.code == "list-marker-without-blank-line")
        .map(|finding| {
            let pos = finding.pos.unwrap();
            (pos.start_offset, pos.end_offset)
        })
        .collect();
    assert_eq!(found, [(49, 60)]);
}

#[test]
fn marker_on_a_lazy_line_ends_a_term_in_a_quote() {
    let html = carve::render(
        "i) %% c\n  > :: t\n  - -\n",
        &carve::RenderOptions::default(),
    );
    assert_eq!(
        html,
        "<ol type=\"i\" data-delim=\")\">\n  <li>\n    <blockquote>\n      <dl>\n        <dt>t</dt>\n      </dl>\n    </blockquote>\n    <ul>\n      <li>-</li>\n    </ul>\n  </li>\n</ol>"
    );
}

#[test]
fn marker_on_a_lazy_line_ends_a_div_paragraph_in_a_quote() {
    let html = carve::render(
        "1. > ::: glossary\n    > [@key]: A\n    >:::\n    - :: term $math$\n",
        &carve::RenderOptions::default(),
    );
    assert_eq!(
        html,
        "<ol>\n  <li>\n    <blockquote>\n      <div class=\"glossary\">\n        <p>[<span class=\"mention\"><strong>@key</strong></span>]: A\n&gt;:::</p>\n      </div>\n    </blockquote>\n    <ul>\n      <li>\n        <dl>\n          <dt>term $math$</dt>\n        </dl>\n      </li>\n    </ul>\n  </li>\n</ol>"
    );
}
