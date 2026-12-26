//! `render_diff` marks a change in a node whose element the profile leaves out (C2-H-165, C2-H-221, carve#8822).

use carve::api::{self, Profile, RenderOptions};
use regex::Regex;

const ONE_TWO: &str = "<del class=\"carve-diff\">one</del><ins class=\"carve-diff\">two</ins>";

/// Each inline node that holds inline nodes, around `@`.
const NODES: [&str; 18] = [
    "*@*",
    "/@/",
    "_@_",
    "~@~",
    "{^@^}",
    "{,@,}",
    "{+@+}",
    "{-@-}",
    "{=@=}",
    "[@]{.x}",
    "[@]{.smallcaps}",
    "[@](/u)",
    "[@](javascript:x)",
    "[@][zz]",
    "^[@]",
    ":foo[@]",
    ":a.b[@]",
    ":index[@]",
];

fn options(profile: Profile) -> RenderOptions {
    let mut opts = RenderOptions::default();
    opts.profile = profile;
    opts
}

fn diff(before: &str, after: &str, opts: &RenderOptions) -> String {
    let old = api::parse(before, &opts.parse_options()).unwrap();
    let next = api::parse(after, &opts.parse_options()).unwrap();
    api::render_diff(&old, &next, opts).unwrap()
}

#[test]
fn the_text_of_a_node_outside_the_profile_is_marked() {
    let link = |text: &str| format!("<a href=\"/u\" rel=\"nofollow ugc\">a n {text} b</a>");
    for (source, profile, expected) in [
        (
            "a [the @]{.x} b",
            Profile::Comment,
            format!("a the {ONE_TWO} b"),
        ),
        (
            "a [the *big* @]{.x} b",
            Profile::Comment,
            format!("a the big {ONE_TWO} b"),
        ),
        (
            "a [the *big* @]{.x} b",
            Profile::Minimal,
            format!("a the big {ONE_TWO} b"),
        ),
        (
            "a {=the @=} b",
            Profile::Minimal,
            format!("a the {ONE_TWO} b"),
        ),
        (
            "a {=the @=} b",
            Profile::Comment,
            format!("a <mark>the {ONE_TWO}</mark> b"),
        ),
        (
            "a [p [n *@*]{.y} q]{.x} b",
            Profile::Comment,
            format!("a p n {ONE_TWO} q b"),
        ),
        (
            "a [n *@*](javascript:x) b",
            Profile::Comment,
            format!("a n {ONE_TWO} b"),
        ),
        (
            "a *n [the @]{.x}* b",
            Profile::Comment,
            format!("a <strong>n the {ONE_TWO}</strong> b"),
        ),
        ("[a [n *@*]{.x} b](/u)", Profile::Comment, link(ONE_TWO)),
        (
            "[a [n *@*](javascript:x) b](/u)",
            Profile::Comment,
            link(&format!("<strong>{ONE_TWO}</strong>")),
        ),
    ] {
        let html = diff(
            &source.replace('@', "one"),
            &source.replace('@', "two"),
            &options(profile),
        );
        assert_eq!(
            html,
            format!("<p>{expected}</p>"),
            "{source} under {profile:?}"
        );
    }
}

#[test]
fn the_old_text_is_marked_where_the_new_node_writes_none() {
    for (before, after) in [
        ("a [one]{.x} b", "a []{.x} b"),
        ("a [one](javascript:x) b", "a [{% c %}](javascript:x) b"),
    ] {
        let html = diff(before, after, &options(Profile::Comment));
        assert_eq!(
            html, "<p>a <del class=\"carve-diff\">one</del> b</p>",
            "{after}"
        );
    }
}

#[test]
fn a_link_is_marked_as_a_whole_when_its_definition_is_refused_now() {
    let link = |word: &str, href: &str| format!("a [n {word} *k*][r]\n\n[r]: {href}\n");
    let html = diff(
        &link("one", "/u"),
        &link("two", "javascript:x"),
        &options(Profile::Comment),
    );
    assert_eq!(
        html,
        "<p>a <del class=\"carve-diff\"><a href=\"/u\" rel=\"nofollow ugc\">n one <strong>k</strong></a></del>\
         <ins class=\"carve-diff\">n two k</ins></p>"
    );
}

/// The change view reads as the new document, and marks a change that the ordinary render shows.
fn check(source: &str, opts: &RenderOptions) {
    // The marks of a `{-x-}` in the text are elements of their own.
    let deleted = Regex::new(
        r#"(?s)<del class="carve-diff">(?:[^<]|<(?:/?[^/d>]|/?d[^e])[^>]*>|<del>.*?</del>)*</del>"#,
    )
    .unwrap();
    let tags = Regex::new(r"<[^>]*>|\s").unwrap();
    let before = source.replace('@', "the *big* one");
    let after = source.replace('@', "the *big* two");
    let html = diff(&before, &after, opts);
    let next = api::render(&after, opts).unwrap();
    let shown = deleted.replace_all(&html, "");
    assert_eq!(
        tags.replace_all(&shown, ""),
        tags.replace_all(&next, ""),
        "{after} under {:?}: {html}",
        opts.profile
    );
    if api::render(&before, opts).unwrap() != next {
        assert!(
            html.contains("class=\"carve-diff\""),
            "{after} under {:?}",
            opts.profile
        );
    }
}

#[test]
fn a_change_in_each_node_is_marked_one_and_two_levels_deep() {
    for profile in [
        Profile::Full,
        Profile::Article,
        Profile::Comment,
        Profile::Minimal,
    ] {
        let opts = options(profile);
        for outer in NODES {
            check(&format!("a {outer} b"), &opts);
            for inner in NODES {
                check(
                    &format!("a {} b", outer.replace('@', &format!("p {inner} q"))),
                    &opts,
                );
            }
        }
    }
}
