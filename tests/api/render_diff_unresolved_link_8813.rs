//! `render_diff` marks a changed reference that resolves to nothing as a whole (C2-H-221, carve#8813).

use carve::api::{self, Profile, RenderOptions};

fn diff(before: &str, after: &str, opts: &RenderOptions) -> String {
    let old = api::parse(before, &opts.parse_options()).unwrap();
    let next = api::parse(after, &opts.parse_options()).unwrap();
    api::render_diff(&old, &next, opts).unwrap()
}

fn replaced(old: &str, new: &str) -> String {
    format!("<del class=\"carve-diff\">{old}</del><ins class=\"carve-diff\">{new}</ins>")
}

#[test]
fn a_reference_that_resolves_to_nothing_is_marked_as_a_whole() {
    let strong = |word: &str| format!("[the <strong>big</strong> {word}][zz]");
    for (before, after, expected) in [
        (
            "[the *big* one][zz]",
            "[the *big* two][zz]",
            replaced(&strong("one"), &strong("two")),
        ),
        (
            "[the one][zz]",
            "[the two][zz]",
            replaced("[the one][zz]", "[the two][zz]"),
        ),
        (
            "![the one][zz]",
            "![the two][zz]",
            replaced("![the one][zz]", "![the two][zz]"),
        ),
        (
            "[a [one][yy]][zz]",
            "[a [two][yy]][zz]",
            replaced("[a [one][yy]][zz]", "[a [two][yy]][zz]"),
        ),
        (
            ":ext[[one][zz]]",
            ":ext[[two][zz]]",
            format!(
                "<span class=\"ext-ext\">{}</span>",
                replaced("[one][zz]", "[two][zz]")
            ),
        ),
        (
            "[the one][zz]\n\n[zz]: /z",
            "[the two][zz]",
            replaced("<a href=\"/z\">the one</a>", "[the two][zz]"),
        ),
        (
            "[the one][zz]",
            "[the two][zz]\n\n[zz]: /z",
            format!("<a href=\"/z\">the {}</a>", replaced("one", "two")),
        ),
    ] {
        let html = diff(before, after, &RenderOptions::default());
        assert_eq!(html, format!("<p>{expected}</p>"), "{before} to {after}");
    }
}

#[test]
fn the_text_of_a_link_that_the_profile_refuses_is_compared() {
    let mut opts = RenderOptions::default();
    opts.profile = Profile::Minimal;
    let html = diff("[a c](/u)", "[b c](/u)", &opts);
    assert_eq!(html, format!("<p>{} c</p>", replaced("a", "b")));
}
