//! What the caption of a claimed list table reads from its document, in a rendered diff.

use carve::api::{Carve, ParseOptions, RenderOptions, TreeReadOptions, extensions};
use carve::api::{decode_tree, encode_tree};
use carve::options::Profile;

fn claiming() -> Carve {
    let mut host = Carve::new();
    host.register(extensions::list_table(
        extensions::ListTableOptions::default(),
    ))
    .expect("extension registers");
    host
}

/// The diff of a document whose list table changes one cell from `b` to `x`.
fn diff(host: &Carve, caption: &str, rest: &str, profile: Profile) -> String {
    let tree = |cell: &str| {
        let source = format!("::: list-table \"C {caption}\"\n- - a\n  - {cell}\n:::\n\n{rest}\n");
        host.parse(&source, &ParseOptions::default())
            .expect("source parses")
    };
    let mut options = RenderOptions::default();
    options.profile = profile;
    host.render_diff(&tree("b"), &tree("x"), &options)
        .expect("diff renders")
}

#[test]
fn a_refused_table_keeps_the_text_of_its_caption() {
    let cell = "<del class=\"carve-diff\">b</del><ins class=\"carve-diff\">x</ins>";
    let cases = [
        (
            "</#H>",
            "= H",
            format!("<p>C H - - a - {cell}</p>\n<p># H</p>"),
        ),
        (
            "*</#H>*",
            "= H",
            format!("<p>C H - - a - {cell}</p>\n<p># H</p>"),
        ),
        (
            "[x][H]",
            "= H",
            format!("<p>C x - - a - {cell}</p>\n<p># H</p>"),
        ),
    ];
    for (caption, rest, expected) in cases {
        for profile in [Profile::Comment, Profile::Minimal] {
            let html = diff(&claiming(), caption, rest, profile);
            assert_eq!(html.trim_end(), expected, "{caption}");
            assert_eq!(html, diff(&Carve::new(), caption, rest, profile));
        }
    }
}

#[test]
fn an_admitted_table_links_its_caption() {
    let cases = [
        ("</#H>", "= H", "<caption>C <a href=\"#H\">H</a></caption>"),
        ("[H][]", "= H", "<caption>C <a href=\"#H\">H</a></caption>"),
        (
            "*</#H>*",
            "= H",
            "<caption>C <strong><a href=\"#H\">H</a></strong></caption>",
        ),
    ];
    for (caption, rest, expected) in cases {
        for profile in [Profile::Full, Profile::Article] {
            let html = diff(&claiming(), caption, rest, profile);
            assert!(html.contains(expected), "{caption}: {html}");
        }
    }
}

/// An equation takes its number after the one of the caption, as in the whole render.
#[test]
fn an_equation_of_the_caption_is_counted() {
    let host = claiming();
    let tree = |cell: &str| {
        let source = format!("::: list-table \"C $$`x`\"\n- - a\n:::\n\n$$`y`\n\n{cell}\n");
        let parsed = host
            .parse(&source, &ParseOptions::default())
            .expect("source parses");
        let numbered = encode_tree(&parsed).replace(
            "\"type\":\"math\"",
            "\"type\":\"math\",\"numberPrefix\":\"E\"",
        );
        decode_tree(&numbered, &TreeReadOptions::default()).expect("tree decodes")
    };
    for profile in [Profile::Full, Profile::Comment] {
        let mut options = RenderOptions::default();
        options.profile = profile;
        let whole = host
            .render_tree(&tree("x"), &options)
            .expect("tree renders");
        let html = host
            .render_diff(&tree("b"), &tree("x"), &options)
            .expect("diff renders");
        let kept = whole.trim_end().trim_end_matches("<p>x</p>");
        assert!(html.starts_with(kept), "{html}\n{whole}");
    }
}
