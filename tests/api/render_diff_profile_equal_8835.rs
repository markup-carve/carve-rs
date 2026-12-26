//! `render_diff` compares what the profile writes as text as that text (C2-H-165, C2-H-219).

use carve::api::{self, DiagnosticCode, Profile, RenderOptions, Tree};

const ONE_TWO: &str = "<del class=\"carve-diff\">one</del><ins class=\"carve-diff\">two</ins>";

fn options(profile: Profile) -> RenderOptions {
    let mut opts = RenderOptions::default();
    opts.profile = profile;
    opts
}

fn parse(source: &str, opts: &RenderOptions) -> Tree {
    api::parse(source, &opts.parse_options()).unwrap()
}

fn try_diff(before: &str, after: &str, opts: &RenderOptions) -> Result<String, api::Error> {
    api::render_diff(&parse(before, opts), &parse(after, opts), opts)
}

fn diff(before: &str, after: &str, opts: &RenderOptions) -> String {
    try_diff(before, after, opts).unwrap()
}

#[test]
fn text_that_the_profile_writes_the_same_has_no_mark() {
    let opts = options(Profile::Comment);
    for (before, after) in [
        ("a [x]{.p}", "a [x]{.q}"),
        ("a [x]{.p} b", "a x b"),
        ("[one *two*]{.x}", "[*one* two]{.x}"),
        ("[one two]{.x}", "[one]{.x} two"),
        ("[it's]{.x} so", "it's so"),
        ("a [n](javascript:x)", "a [*n*](javascript:y)"),
        ("a [n](javascript:x) b", "a n b"),
        ("[a [n](javascript:x) b][zz]", "[a n b][zz]"),
        ("[a [n](javascript:x) b](/u)", "[a n b](/u)"),
        ("a {# c #}b", "a b"),
        ("a {% c %}b", "a b"),
        ("a\n%% c\nb", "a\nb"),
        ("*a [x]{.p}* b", "*a x* b"),
        ("- a [x]{.p}", "- a [x]{.q}"),
        ("a [x[^n]]{.p}\n\n[^n]: N", "a x[^n]\n\n[^n]: N"),
        ("a [^n]\n\n[^n]: N", "a \\[^n]\n\n[^n]: N"),
    ] {
        let next = api::render(after, &opts).unwrap();
        assert_eq!(api::render(before, &opts).unwrap(), next, "{before}");
        assert_eq!(diff(before, after, &opts), next, "{before} to {after}");
    }
}

#[test]
fn the_change_of_the_written_text_alone_is_marked() {
    for (before, after, profile, expected) in [
        (
            "[a [x]{.p}]{.s} one",
            "[a [x]{.q}]{.s} two",
            Profile::Comment,
            "a x @",
        ),
        ("a [x]{.p} b one", "a x b two", Profile::Comment, "a x b @"),
        (
            "a [*n* one](javascript:x)",
            "a [n two](javascript:y)",
            Profile::Comment,
            "a n @",
        ),
        ("a `r`{=html} one", "a r two", Profile::Article, "a r @"),
    ] {
        assert_eq!(
            diff(before, after, &options(profile)),
            format!("<p>{}</p>", expected.replace('@', ONE_TWO)),
            "{before} to {after}"
        );
    }
}

#[test]
fn a_reference_to_a_degraded_heading_reads_as_in_the_render() {
    let opts = options(Profile::Comment);
    assert_eq!(
        diff("see [h][] one\n\n= h", "see [h][] two\n\n= h", &opts),
        format!("<p>see [h][] {ONE_TWO}</p>\n<p># h</p>")
    );
    assert_eq!(
        diff(
            "[a [b </#h>](javascript:x)](/u) one\n\n# h",
            "[a [b </#h>](javascript:x)](/u) two\n\n# h",
            &opts
        ),
        format!("<p><a href=\"/u\" rel=\"nofollow ugc\">a b h</a> {ONE_TWO}</p>\n<p># h</p>")
    );
}

#[test]
fn a_definition_that_writes_nothing_stays_as_it_is() {
    let mut opts = options(Profile::Comment);
    opts.roundtrip = true;
    let definition = "{$u}: [t](javascript:x)";
    assert_eq!(
        diff(
            &format!("one\n\n{definition}"),
            &format!("two\n\n{definition}"),
            &opts
        ),
        format!("<p>{ONE_TWO}</p>\n<template data-carve-snippets>{definition}</template>")
    );
    opts.roundtrip = false;
    opts.strict_losses = true;
    opts.allow_losses = vec![DiagnosticCode::ProfileConstructDegraded];
    for definition in ["{$u}: [t](javascript:x)", "[^n]: [t](javascript:x)"] {
        assert_eq!(
            diff(
                &format!("one\n\n{definition}"),
                &format!("two\n\n{definition}"),
                &opts
            ),
            format!("<p>{ONE_TWO}</p>")
        );
    }
}

#[test]
fn a_lone_image_that_the_profile_writes_as_text_is_a_plain_paragraph() {
    assert_eq!(
        diff(
            "- ![i](i.png)",
            "- ![i](i.png)\n  ^ x",
            &options(Profile::Minimal)
        ),
        "<ul>\n  <li>[img: i]\n    <ins class=\"carve-diff\">\n      <p>x</p>\n    </ins>\n  </li>\n</ul>"
    );
}

#[test]
fn the_authored_change_is_marked_without_a_profile() {
    assert_eq!(
        diff("a [x]{.p}", "a [x]{.q}", &RenderOptions::default()),
        "<p>a <del class=\"carve-diff\"><span class=\"p\">x</span></del>\
         <ins class=\"carve-diff\"><span class=\"q\">x</span></ins></p>"
    );
}

#[test]
fn a_degraded_table_keeps_its_line_breaks() {
    for profile in [Profile::Comment, Profile::Minimal] {
        assert_eq!(
            diff("|= H |\n| one |\n", "|= H |\n| two |\n", &options(profile)),
            format!("<p>H<br>\n{ONE_TWO}</p>")
        );
    }
}

/// The tree of `source` with `edit` applied to each inline node of its last paragraph.
fn edited(
    source: &str,
    opts: &RenderOptions,
    edit: fn(&mut serde_json::Map<String, serde_json::Value>),
) -> Tree {
    let mut tree =
        serde_json::from_str::<serde_json::Value>(&api::encode_tree(&parse(source, opts))).unwrap();
    let blocks = tree["children"].as_array_mut().unwrap();
    let last = blocks
        .iter_mut()
        .rfind(|node| node["type"] == "paragraph")
        .unwrap();
    for node in last["children"].as_array_mut().unwrap() {
        edit(node.as_object_mut().unwrap());
    }
    api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default()).unwrap()
}

#[test]
fn a_tree_without_results_is_resolved_before_its_text_is_read() {
    let opts = options(Profile::Comment);
    let bare = |word: &str| {
        let source = format!("= h\n\na </#h> [n][r] {word}\n\n[r]: javascript:x");
        edited(&source, &opts, |node| {
            node.remove("href");
        })
    };
    let (before, after) = (bare("one"), bare("two"));
    let next = api::render_tree(&after, &opts).unwrap();
    assert_eq!(next, "<p># h</p>\n<p>a h n two</p>");
    assert_eq!(
        api::render_diff(&before, &after, &opts).unwrap(),
        next.replace("two", ONE_TWO)
    );
}

#[test]
fn a_degraded_reference_shows_the_selected_form_of_its_target() {
    let mut opts = options(Profile::Comment);
    opts.xref_display = true;
    let full = |word: &str| {
        let source = format!("{{#f}}\n![a](b)\n^ Figure #: Mass\n\nsee </#f> {word}");
        edited(&source, &opts, |node| {
            if node["type"] == "xref" {
                node.insert("display".into(), "full".into());
            }
        })
    };
    let (before, after) = (full("one"), full("two"));
    let next = api::render_tree(&after, &opts).unwrap();
    assert!(next.ends_with("<p>see Figure 1: Mass two</p>"), "{next}");
    assert_eq!(
        api::render_diff(&before, &after, &opts).unwrap(),
        next.replace("two", ONE_TWO)
    );
}

#[test]
fn a_loss_of_the_old_tree_is_refused_under_strict_losses() {
    let mut opts = options(Profile::Comment);
    opts.strict_losses = true;
    for lost in ["[x]{.p} y", "y [n](javascript:x)", "y {% c %}z"] {
        assert!(try_diff(lost, "z", &opts).is_err(), "{lost}");
    }
    opts.allow_losses = vec![DiagnosticCode::ProfileConstructDegraded];
    assert_eq!(diff("[one]{.p}", "two", &opts), format!("<p>{ONE_TWO}</p>"));
}

#[test]
fn a_loss_of_the_old_tree_counts_unless_its_own_code_is_allowed() {
    let refused = DiagnosticCode::DestinationDenied;
    let degraded = DiagnosticCode::ProfileConstructDegraded;
    let mut opts = options(Profile::Comment);
    opts.strict_losses = true;
    for (before, own, other) in [
        ("y [n](javascript:x)\n", refused, degraded),
        ("y [n]{.c}\n", degraded, refused),
    ] {
        opts.allow_losses = vec![];
        assert!(try_diff(before, "z\n", &opts).is_err(), "{before}");
        opts.allow_losses = vec![other];
        assert!(try_diff(before, "z\n", &opts).is_err(), "{before}");
        opts.allow_losses = vec![own];
        assert!(try_diff(before, "z\n", &opts).is_ok(), "{before}");
    }
}

#[test]
fn nested_texts_are_compared_once() {
    let nest = |tail: &str, word: &str| {
        let open = "{+".repeat(60);
        format!("{open}x{} {word}\n", format!(" {tail}+}}").repeat(60))
    };
    let opts = options(Profile::Comment);
    let parse = |source: &str| api::parse(source, &opts.parse_options()).unwrap();
    let (before, after) = (nest("a [b]{.p}", "one"), nest("a b", "two"));
    let html = api::render_diff(&parse(&before), &parse(&after), &opts).unwrap();
    let render = |source: &str| api::render(source, &opts).unwrap();
    assert_eq!(html, render(&after).replace("two", ONE_TWO));
}
