//! carve#7892, C2-I-118: a mark read at the depth cap that can close but closes
//! nothing inside its bracket stays a closer only; it never opens.
use carve::RenderOptions;

fn count(source: &str, tag: &str) -> usize {
    carve::try_render(source, &RenderOptions::default())
        .unwrap()
        .matches(tag)
        .count()
}

#[test]
fn capped_star_behind_unclosed_brackets_does_not_open() {
    // Star 66 is read with 200 entries open: text as an opener, so stars 0 to 65 pair.
    assert_eq!(count(&format!("{}x", "[[*".repeat(69)), "<strong>"), 33);
}

#[test]
fn capped_slash_behind_unclosed_brackets_does_not_open() {
    assert_eq!(count(&format!("{}x", "[[/".repeat(69)), "<em>"), 33);
}

#[test]
fn fuzz_openers_only_input() {
    assert_eq!(count(&format!("{}[x", "[{^*".repeat(99)), "<strong>"), 33);
}

#[test]
fn capped_braced_closer_pairs_across_unclosed_brackets() {
    let source = format!("{}*}}x", "{*[".repeat(100));
    let html = carve::try_render(&source, &RenderOptions::default()).unwrap();
    assert!(html.ends_with("<strong>[</strong>x</p>"), "{html}");
}

#[test]
fn capped_closer_pairs_behind_a_brace_in_a_later_bracket() {
    // The bracket `[{]` forms nothing, so the capped star closes the strong across it.
    let source = format!("*x{}*[{{]", "[".repeat(199));
    let html = carve::try_render(&source, &RenderOptions::default()).unwrap();
    assert!(html.starts_with("<p><strong>x"), "{html}");
}
