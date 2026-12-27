//! C2-H-163, C2-H-165: the text of a link that the `comment` profile refuses, in every output.

use carve::api::{self, ParseOptions, Tree};
use carve::export::{self, ExportOptions};
use carve::options::{Profile, RenderOptions};

/// Each node with its text in a link written as text, and its HTML where `comment` keeps it.
const NODES: &[(&str, &str, Option<&str>)] = &[
    ("[^n]", "[^n]", None),
    ("^[note]", "note", None),
    ("^[x *y* [^n]]", "x y [^n]", None),
    ("![x](i.png)", "[img: x]", None),
    ("[x]{.r}", "x", None),
    ("`<b>`{=html}", "<b>", None),
    ("$`x`", "x", None),
    ("HTML", "HTML", None),
    ("[y ![z](z.png)](/v)", "y [img: z]", None),
    ("[y ^[z]](javascript:2)", "y z", None),
    ("`c`", "c", Some("<code>c</code>")),
    (
        ":color[red]",
        "red",
        Some("<span class=\"ext-color\">red</span>"),
    ),
    (
        ":index[term]",
        "term",
        Some("<span class=\"ext-index\">term</span>"),
    ),
    ("{=m=}", "m", Some("<mark>m</mark>")),
];

const PLACES: &[(&str, &str)] = &[
    ("", ""),
    ("= ", ""),
    ("|= h |\n| ", " |"),
    ("![p](p.png)\n^ ", ""),
    ("q[^f]\n\n[^f]: ", ""),
    ("q^[", "]"),
];

fn tree(content: &str) -> Tree {
    let source = format!("{content}\n\n[^n]: N\n\n*[HTML]: Hyper\n");
    api::parse(source.as_str(), &ParseOptions::default()).unwrap()
}

fn options(profile: Profile) -> RenderOptions {
    let mut value = RenderOptions::default();
    value.profile = profile;
    value
}

fn html(content: &str, profile: Profile) -> String {
    api::render_tree(&tree(content), &options(profile)).unwrap()
}

/// The Markdown, plain text and ANSI exports.
fn exports(content: &str, profile: Profile) -> [String; 3] {
    let tree = tree(content);
    let mut value = ExportOptions::default();
    value.profile = profile;
    [
        export::to_markdown(&tree, &value).unwrap().output,
        export::to_plain_text(&tree, &value).unwrap().output,
        export::to_ansi(&tree, &value).unwrap().output,
    ]
}

fn degraded(source: &str) -> Vec<String> {
    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    let mut value = ExportOptions::default();
    value.profile = Profile::Comment;
    let exported = export::to_plain_text(&tree, &value).unwrap().diagnostics;
    let rendered = api::render_tree_with_diagnostics(&tree, &options(Profile::Comment))
        .unwrap()
        .diagnostics;
    let kinds = |entries: Vec<api::Entry>| -> Vec<String> {
        entries
            .into_iter()
            .filter(|entry| entry.code == "profile-construct-degraded")
            .filter_map(|entry| Some(entry.message.rsplit_once(": ")?.1.to_string()))
            .collect()
    };
    let kinds = [kinds(exported), kinds(rendered)];
    assert_eq!(kinds[0], kinds[1], "{source}");
    kinds.into_iter().next().unwrap()
}

#[test]
fn the_notes_of_the_ticket_stay_without_a_note_section() {
    let source = "[a[^n] ^[note]](javascript:1)";
    assert_eq!(html(source, Profile::Comment), "<p>a[^n] note</p>");
    assert_eq!(
        exports(source, Profile::Comment),
        ["a[^n\\] note\n", "a[^n] note\n", "a[^n] note\n"]
    );
}

#[test]
fn each_node_leaves_its_text() {
    for (source, text, kept) in NODES {
        let refused = format!("[a {source}](javascript:1)");
        let escaped = text.replace('<', "&lt;").replace('>', "&gt;");
        let inner = kept.map_or_else(|| escaped.clone(), str::to_string);
        let link = |text: &str| format!("<a href=\"/u\" rel=\"nofollow ugc\">{text}</a>");
        let html = |content: &str| html(content, Profile::Comment);

        assert_eq!(html(&refused), format!("<p>a {escaped}</p>"));
        let nested = format!("[b {refused}](/u)");
        let accepted = link(&format!("b a {inner}"));
        assert_eq!(html(&nested), format!("<p>{accepted}</p>"));
        assert_eq!(
            html(&format!("[c [b {refused}](javascript:3)](/u)")),
            format!("<p>{}</p>", link(&format!("c b a {inner}")))
        );
        assert_eq!(
            html(&format!("{nested} {refused}")),
            format!("<p>{accepted} a {escaped}</p>")
        );

        let [markdown, plain, ansi] = exports(&nested, Profile::Comment);
        assert_eq!(markdown.replace('\\', ""), format!("[b a {text}](/u)\n"));
        assert_eq!(plain, format!("b a {text}\n"));
        assert!(ansi.contains(&format!("b a {text}\u{1b}[0m")), "{ansi:?}");
    }
}

#[test]
fn a_refused_link_inside_a_link_writes_its_nodes_as_that_link_does() {
    let profiles = [
        Profile::Comment,
        Profile::Minimal,
        Profile::Article,
        Profile::Full,
    ];
    for (before, after) in PLACES {
        for (source, ..) in NODES {
            let inside = format!("{before}[b [a {source}](javascript:1)](/u){after}");
            let direct = format!("{before}[b a {source}](/u){after}");
            for profile in profiles {
                assert_eq!(html(&inside, profile), html(&direct, profile), "{inside}");
                // Under `comment` an export writes the refused link as text, marks included.
                if profile != Profile::Comment {
                    assert_eq!(
                        exports(&inside, profile),
                        exports(&direct, profile),
                        "{inside}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_bracket_of_the_text_is_escaped_inside_a_markdown_label() {
    let markdown = |content: &str| exports(content, Profile::Comment)[0].clone();
    assert_eq!(
        markdown("[a [b [^n]](javascript:1)](/u)"),
        "[a b \\[^n\\]](/u)\n"
    );
    assert_eq!(markdown("[b [^n]](javascript:1)"), "b [^n\\]\n");
}

#[test]
fn a_reference_to_a_degraded_heading_opens_no_link() {
    let refused = "[a [![x](i.png)](javascript:1)]";
    assert_eq!(degraded(&format!("{refused}[h]\n\n= h\n")), ["heading."]);
    assert_eq!(
        degraded(&format!("{refused}[h]\n\n= h\n\n[h]: #h\n")),
        ["image.", "heading.", "link_reference_definition."]
    );
    assert_eq!(
        degraded(&format!("{refused}(#h)\n\n= h\n")),
        ["image.", "heading."]
    );
}

#[test]
fn the_change_view_writes_the_same_text() {
    let view = |content: &str| {
        let [old, next] = ["one", "two"].map(|word| {
            let source = format!("{content} {word}\n\n= h\n");
            api::parse(source.as_str(), &ParseOptions::default()).unwrap()
        });
        api::render_diff(&old, &next, &options(Profile::Comment)).unwrap()
    };
    let change = "<del class=\"carve-diff\">one</del><ins class=\"carve-diff\">two</ins>";
    assert_eq!(
        view("[a[^n] ^[note] :index[t]](javascript:1)"),
        format!("<p>a[^n] note t {change}</p>\n<p># h</p>")
    );
    assert_eq!(
        view("[a [*b* ^[c]](javascript:1)](#h)"),
        format!(
            "<p><a href=\"#h\" rel=\"nofollow ugc\">a <strong>b</strong> c</a> {change}</p>\n<p># h</p>"
        )
    );
}

#[test]
fn a_citation_and_a_missing_number_write_nothing() {
    let source = |children: &str| {
        let link = format!(
            r#"{{"type":"link","href":"javascript:1","children":[{{"type":"text","value":"a"}},{children}]}}"#
        );
        let json = format!(
            r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":[{link},{{"type":"text","value":" b"}}]}}]}}"#
        );
        api::decode_tree(&json, &api::TreeReadOptions::default()).unwrap()
    };
    let citation = source(r#"{"type":"citation_group","raw":"[@k]","children":[]}"#);
    let number = source(r#"{"type":"caption_number"}"#);
    let empty = api::parse("c\n", &ParseOptions::default()).unwrap();
    for tree in [citation, number] {
        let options = options(Profile::Comment);
        assert_eq!(api::render_tree(&tree, &options).unwrap(), "<p>a b</p>");
        assert_eq!(
            api::render_diff(&empty, &tree, &options).unwrap(),
            "<p><del class=\"carve-diff\">c</del><ins class=\"carve-diff\">a b</ins></p>"
        );
    }
}

/// C2-H-160: link text writes no destination of its own, so an autolink there has none to refuse.
#[test]
fn a_refused_autolink_is_reported_only_where_its_destination_is_written() {
    let paths = |source: &str| -> Vec<String> {
        let rendered = api::render_with_diagnostics(source, &options(Profile::Comment)).unwrap();
        let denied = rendered.diagnostics.into_iter();
        denied
            .filter(|entry| entry.code == "destination-denied")
            .filter_map(|entry| entry.path)
            .collect()
    };
    let none: [&str; 0] = [];
    assert_eq!(paths("[o <javascript:9>](/u)"), none);
    assert_eq!(paths("[o [p <javascript:9>](javascript:1)](/u)"), none);
    assert_eq!(
        paths("[o <javascript:9>](/u) <javascript:8>"),
        ["/children/0/children/2/href"]
    );
    assert_eq!(
        html("[o <javascript:9>](/u)", Profile::Comment),
        "<p><a href=\"/u\" rel=\"nofollow ugc\">o javascript:9</a></p>"
    );
}

#[test]
fn a_strict_change_view_refuses_an_autolink_where_the_render_does() {
    let mut strict = options(Profile::Comment);
    strict.strict_losses = true;
    let empty = api::parse("", &ParseOptions::default()).unwrap();
    for (source, accepted) in [
        ("[x <javascript:1>](/u)", true),
        ("[x *y <javascript:1>*](/u)", true),
        ("- [x <javascript:1>](/u)", true),
        ("> [x :kbd[<javascript:1>]](/u)", true),
        ("[x [y <javascript:1>](/v)](/u)", true),
        ("[x](/u) <javascript:1>", false),
        ("*<javascript:1>*", false),
        ("[x <javascript:1>][h]\n\n= h\n", false),
    ] {
        let tree = api::parse(source, &ParseOptions::default()).unwrap();
        let rendered = api::render_tree(&tree, &strict);
        let deleted = api::render_diff(&tree, &empty, &strict);
        assert_eq!(deleted.is_ok(), rendered.is_ok(), "{source}");
        assert_eq!(deleted.is_ok(), accepted, "{source}: {deleted:?}");
    }
}
