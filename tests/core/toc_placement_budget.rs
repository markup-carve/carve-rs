//! carve#7241: repeated TOC placements share one output budget (port of
//! carve-js `test/toc-placement-budget-7241.test.ts`).

use carve::api::{Carve, RenderOptions, extensions};
use carve::options::Mode;
use std::fmt::Write as _;

const NAV: &str = "<nav class=\"toc\" aria-label=\"Table of contents\">";
const FIRST: &str = "<li><a href=\"#Heading-number-0-with-length\">";

fn host(renderers: bool) -> Carve {
    let mut bundle = extensions::toc_placement(extensions::TocPlacementOptions::default());
    if !renderers {
        bundle = bundle.without_renderers();
    }
    let mut host = Carve::new();
    host.register(bundle).unwrap();
    host
}

fn render(source: &str) -> String {
    host(true)
        .render(source, &RenderOptions::default())
        .unwrap()
}

fn source(k: usize) -> String {
    let mut headings = String::new();
    for i in 0..50 {
        let _ = write!(headings, "# Heading number {i} with length\n\n");
    }
    "::: toc\n:::\n\n".repeat(k) + &headings
}

fn count(haystack: &str, needle: &str) -> usize {
    haystack.matches(needle).count()
}

fn empty_nav() -> String {
    format!("{NAV}</nav>")
}

#[test]
fn placements_stay_linear_and_keep_a_named_nav_at_every_directive() {
    let control = render(&source(1));
    let one_nav = &control[..control.find("</nav>").unwrap() + "</nav>".len()];
    for k in [1, 10, 1000, 20_000] {
        let input = source(k);
        let html = render(&input);
        let full = count(&html, FIRST);
        let empty = count(&html, &empty_nav());
        assert_eq!(count(&html, NAV), k);
        assert_eq!(full + empty, k);
        if k <= 10 {
            assert_eq!(empty, 0);
        } else {
            assert!(empty > 0, "{k}");
        }
        assert!(
            full * one_nav.len() <= 1_000_000.max(8 * input.len()),
            "{k}"
        );
        assert!(html.len() <= 1_000_000 + 16 * input.len(), "{k}");
    }
}

#[test]
fn the_renderer_free_fallback_is_bounded() {
    let input = source(1000);
    let html = host(false)
        .render(&input, &RenderOptions::default())
        .unwrap();
    assert_eq!(count(&html, "<div class=\"toc\">"), 1000);
    assert!(count(&html, FIRST) > 0);
    assert!(html.len() <= 1_000_000 + 16 * input.len());
}

#[test]
fn static_mode_uses_the_same_budget_silently() {
    let opts = {
        let mut value = RenderOptions::default();
        value.mode = Mode::Static;
        value
    };
    let html = host(true).render(&source(1000), &opts).unwrap();
    assert!(count(&html, &empty_nav()) > 0);
    assert_eq!(count(&html, NAV), 1000);
    let rendered = host(true)
        .render_with_diagnostics(&source(1000), &RenderOptions::default())
        .unwrap();
    assert!(count(&rendered.html, &empty_nav()) > 0);
    assert_eq!(rendered.diagnostics, []);
}

#[test]
fn indentation_in_a_deep_list_is_charged() {
    let mut deep = String::new();
    for level in 1..=6 {
        let _ = write!(deep, "{} H\n\n", "#".repeat(level));
    }
    deep += &"###### B\n\n".repeat(1000);
    let input = "::: toc\n:::\n\n".repeat(100) + &deep;
    let html = render(&input);
    let one = render(&format!("::: toc\n:::\n\n{deep}"));
    let nav = &one[..one.find("</nav>").unwrap() + "</nav>".len()];
    let full = count(&html, "<li><a href=\"#H\">");
    assert!(count(&html, &empty_nav()) > 0);
    assert!(full * nav.len() <= 1_000_000.max(8 * input.len()));
}

#[test]
fn windows_nesting_and_siblings_share_the_budget() {
    let input = "# A\n\n## B\n\n{depth=1}\n::: toc\n:::\n\n> ::: toc \"Contents\"\n> :::\n\n{from=2 to=2}\n::: toc\n:::\n";
    let html = render(input);
    assert_eq!(count(&html, "<nav class=\"toc\""), 3);
    assert_eq!(count(&html, "<a href=\"#A\">A</a>"), 2);
    assert_eq!(count(&html, "<a href=\"#B\">B</a>"), 2);
    let html = render("::: toc\n::: toc\n:::\n:::\n\n= A\n");
    assert_eq!(count(&html, "<nav class=\"toc\""), 2);
    assert_eq!(count(&html, "<li><a href=\"#A\">A</a></li>"), 2);
    assert!(!html.contains("<div class=\"toc\">"), "{html}");
}

#[test]
fn one_placement_keeps_its_whole_list_past_the_floor() {
    // A single placement is never charged (C2-X-077), so its list stays even
    // where the written nav outgrows max(1 MB, 8 x source bytes).
    let input = format!("::: toc\n:::\n\n{}", "# a\n".repeat(40_000));
    let html = render(&input);
    let nav = &html[..html.find("</nav>").unwrap()];
    assert!(nav.len() > 1_000_000.max(8 * input.len()));
    assert_eq!(count(nav, "<li><a href=\"#a"), 40_000);
}
