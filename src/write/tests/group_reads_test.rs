use super::*;
use std::fmt::Write as _;

/// The characters the read-back parses of `fmt` take on `n` paragraphs of `shape`.
fn read_chars(shape: &str, n: usize) -> (usize, usize) {
    let mut src = String::new();
    for i in 0..n {
        let _ = write!(src, "{shape} w{i}\n\n");
    }
    let arena = crate::Arena::for_input(&src);
    let doc = crate::parse_resolved_in(&src, &crate::RenderOptions::default(), &arena)
        .unwrap_or_default();
    let pool = Pool::new();
    let before = READ_CHARS.with(std::cell::Cell::get);
    let (out, losses) = format_view(V::Doc(&doc), &pool, Some(&src), &Settings::default());
    assert!(!out.is_empty() && losses.is_empty());
    (READ_CHARS.with(std::cell::Cell::get) - before, src.len())
}

/// carve-rs#4779, carve-rs#4780: a text the rounds of a group wrote before is not parsed again, and the
/// parses grow with the page.
#[test]
fn rounds_read_a_written_text_once() {
    // Each text read once is about 5 and 2.2 times the page; reading the repeats again took 8.4 and 2.9.
    for (shape, tenths) in [(r"x{#a\_--}", 60), (r"{_=\._}", 25)] {
        let (small, small_src) = read_chars(shape, 64);
        let (large, large_src) = read_chars(shape, 256);
        assert!(
            large * 10 <= tenths * large_src,
            "{shape}: {large} characters read for {large_src}"
        );
        assert!(
            large * small_src <= small * large_src * 11 / 10,
            "{shape}: {small} then {large}"
        );
    }
}
