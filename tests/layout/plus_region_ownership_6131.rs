//! A plus region takes a line only when the block pass keeps it in the target.
use carve::options::RenderOptions;

fn html(source: &str) -> String {
    carve::render(source, &RenderOptions::default())
}

#[test]
fn a_description_past_the_nesting_limit_ends_the_region() {
    let at = |quotes: usize| html(&format!("{}a\n+\n:: x\n: y\n", "> ".repeat(quotes)));
    assert!(at(199).ends_with("</blockquote>\n<p>: y</p>"));
    // One level less leaves room for the description.
    assert!(at(198).contains("<dd>y</dd>"));
    assert!(at(198).ends_with("</blockquote>"));
}

#[test]
fn a_term_at_the_nesting_limit_stays_in_the_region() {
    let out = html(&format!("{}a\n+\n:: x\n:: y\n", "> ".repeat(199)));
    assert!(out.contains("<dt>y</dt>") && out.ends_with("</blockquote>"));
}

#[test]
fn an_unprefixed_closer_keeps_an_attached_comment_in_the_region() {
    let expected = "<ol>\n  <li>\n    <blockquote><p>q</p></blockquote>\n  </li>\n</ol>";
    for closer in ["%%%", "  %%%%"] {
        assert_eq!(html(&format!("1. +\n> %%%\n{closer}\n> q\n")), expected);
    }
}

#[test]
fn a_run_too_short_or_behind_a_quote_mark_is_no_closer() {
    for line in ["%%%", "> > %%%%"] {
        let source = format!("1. +\n> %%%%\n{line}\n> q\n");
        assert!(
            !html(&source).contains("<li>\n    <blockquote><p>q"),
            "{source}"
        );
    }
}

#[test]
fn a_host_list_marker_ends_a_region_with_an_open_div() {
    assert_eq!(
        html("- +\n> ::: note\n- l\n"),
        "<ul>\n  <li>\n    <blockquote>\n      <aside class=\"admonition note\" aria-label=\"Note\">\n\n      </aside>\n    </blockquote>\n  </li>\n  <li>l</li>\n</ul>"
    );
}
