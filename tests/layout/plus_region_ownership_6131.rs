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

/// An attached line block reads its lazy lines as the plus-free form does (C2-B-024, C2-B-253).
fn assert_same(attached: &str, plain: &str, stanza: &str) {
    let out = html(attached);
    assert_eq!(out, html(plain), "{attached}");
    assert!(out.contains(stanza), "{out}");
}

#[test]
fn a_lazy_line_of_an_attached_stanza_keeps_its_indent() {
    assert_same(
        "- +\n> ::: |\n> q\n : i\n",
        "- > ::: |\n  > q\n   : i\n",
        "<p>q<br>\n&nbsp;: i</p>",
    );
}

#[test]
fn a_lazy_line_keeps_an_attached_line_block_open() {
    let stanza = "<p>first<br>\nlazy<br>\nsecond</p>";
    // CC-8415, copied until the spec pin reaches it.
    assert_same(
        "- a\n+\n> ::: |\n> first\nlazy\n> second\n> :::\n",
        "- a\n\n  > ::: |\n  > first\n  lazy\n  > second\n  > :::\n",
        stanza,
    );
    assert_same(
        "- +\n:: x\n: ::: |\n  first\nlazy\n  second\n  :::\n",
        "- :: x\n  : ::: |\n    first\n  lazy\n    second\n    :::\n",
        stanza,
    );
}

#[test]
fn a_line_that_ends_an_attached_stanza_ends_the_region() {
    for (line, after) in [
        ("# h", "<section id=\"h\">\n  <h1>h</h1>\n</section>"),
        ("- l", "<ul>\n  <li>l</li>\n</ul>"),
        ("{.c}\nz", "<p class=\"c\">z</p>"),
        ("\nlazy", "<p>lazy</p>"),
    ] {
        let out = html(&format!("1. +\n> ::: |\n> q\n{line}\n"));
        assert!(out.contains("<p>q</p>"), "{out}");
        assert!(out.ends_with(&format!("</ol>\n{after}")), "{out}");
    }
}
