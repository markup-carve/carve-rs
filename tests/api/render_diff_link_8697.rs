//! `render_diff` of a changed link: its notes stand behind it, and its text holds no link (carve#8697).

use carve::api::{self, RenderOptions};

const NOTE: &str = "\n\n[^1]: n\n";
const MARK: &str = "<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a>";
const OLD_MARK: &str = "<a href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a>";

fn diff(before: &str, after: &str) -> String {
    let opts = RenderOptions::default();
    let old = api::parse(before, &opts.parse_options()).unwrap();
    let next = api::parse(after, &opts.parse_options()).unwrap();
    api::render_diff(&old, &next, &opts).unwrap()
}

fn ins(html: &str) -> String {
    format!("<ins class=\"carve-diff\">{html}</ins>")
}

fn del(html: &str) -> String {
    format!("<del class=\"carve-diff\">{html}</del>")
}

/// C2-H-088
#[test]
fn the_note_marks_of_a_changed_link_stand_behind_it() {
    let n = ins("n ");
    let link = format!("<a href=\"/v\">l {n}x</a>{MARK}");
    for (before, after, expected) in [
        ("[l x[^1]](/v)", "[l n x[^1]](/v)", format!("<p>{link}</p>")),
        (
            "- [l x[^1]](/v)",
            "- [l n x[^1]](/v)",
            format!("<li>{link}</li>"),
        ),
        (
            "> [l x[^1]](/v)",
            "> [l n x[^1]](/v)",
            format!("<blockquote><p>{link}</p></blockquote>"),
        ),
        (
            "|= H |\n| [l x[^1]](/v) |",
            "|= H |\n| [l n x[^1]](/v) |",
            format!("<td>{link}</td>"),
        ),
        (
            "*[l x[^1]](/v)*",
            "*[l n x[^1]](/v)*",
            format!("<strong>{link}</strong>"),
        ),
        (
            "[l *x[^1]*](/v)",
            "[l n *x[^1]*](/v)",
            format!("<a href=\"/v\">l {n}<strong>x</strong></a>{MARK}"),
        ),
        (
            "[*l x[^1]*](/v)",
            "[*l n x[^1]*](/v)",
            format!("<a href=\"/v\"><strong>l {n}x</strong></a>{MARK}"),
        ),
        (
            "[l x](/v)",
            "[l x[^1]](/v)",
            format!("<a href=\"/v\">l x</a>{}", ins(MARK)),
        ),
        (
            "[l x[^1]](/v)",
            "[l x](/v)",
            format!("<a href=\"/v\">l x</a>{}", del(OLD_MARK)),
        ),
        (
            "[a *x[^1][^1]* t](/v)",
            "[b *x[^1][^1]* t](/v)",
            format!(
                "<a href=\"/v\">{}{} <strong>x</strong> t</a>{MARK}{}",
                del("a"),
                ins("b"),
                MARK.replace("fnref1", "fnref1-2")
            ),
        ),
        (
            "[a x{^2^}](/v)",
            "[b x{^2^}](/v)",
            format!("<a href=\"/v\">{}{} x<sup>2</sup></a>", del("a"), ins("b")),
        ),
    ] {
        let html = diff(&format!("{before}{NOTE}"), &format!("{after}{NOTE}"));
        assert!(html.contains(&expected), "{after}: {html}");
    }
}

#[test]
fn one_run_of_deleted_marks_stands_before_one_of_inserted_marks() {
    let html = diff(
        "[[^1] a](/v)\n\n[^1]: n\n",
        "[x[^2][^1] a](/v)\n\n[^1]: n\n\n[^2]: m\n",
    );
    let added =
        format!("{MARK}<a id=\"fnref2\" href=\"#fn2\" role=\"doc-noteref\"><sup>2</sup></a>");
    let expected = format!(
        "<a href=\"/v\">{} a</a>{}{}",
        ins("x"),
        del(OLD_MARK),
        ins(&added)
    );
    assert!(html.contains(&expected), "{html}");
}

/// C2-H-081
#[test]
fn a_changed_link_writes_no_anchor_in_its_text() {
    for (before, after, old, new, start) in [
        ("[a [b](/w)](/v)", "[a [c](/w)](/v)", "b", "c", "a "),
        (
            "[a <https://x.y> b](/v)",
            "[a <https://x.y> c](/v)",
            "b",
            "c",
            "a https://x.y ",
        ),
        (
            "[a [b][zz]](/v)",
            "[a [c][zz]](/v)",
            "[b][zz]",
            "[c][zz]",
            "a ",
        ),
    ] {
        let expected = format!("<p><a href=\"/v\">{start}{}{}</a></p>", del(old), ins(new));
        assert_eq!(diff(before, after), expected, "{after}");
    }
}

/// The body of an inline footnote stands in the endnotes, so its place keeps the mark alone.
#[test]
fn a_changed_inline_footnote_keeps_its_mark() {
    for (before, after, expected) in [
        (
            "[x^[old]](/u)",
            "[x^[new]](/u)",
            format!("<p><a href=\"/u\">x</a>{MARK}</p>"),
        ),
        ("x^[old]", "x^[new]", format!("<p>x{MARK}</p>")),
    ] {
        let html = diff(before, after);
        assert!(html.contains(&expected), "{after}: {html}");
        let note = |id: &str, text: &str| {
            format!("<li{id}>\n        <p>{text}<a href=\"#fnref1\" role=\"doc-backlink\"")
        };
        let (old, new) = (note("", "old"), note(" id=\"fn1\"", "new"));
        let old = html.find(&old).unwrap_or_else(|| panic!("{html}"));
        assert!(html.find(&new).is_some_and(|new| old < new), "{html}");
    }
}

/// C2-H-080: the blocks of a long description stand behind the paragraph, not in the link.
#[test]
fn the_long_description_of_an_image_stays_outside_a_changed_link() {
    let tree = |text: &str| {
        let description = [
            serde_json::json!({"type": "paragraph", "children": [{"type": "text", "value": "\u{20ac}\u{20ac}"}]}),
        ];
        let image = serde_json::json!({"type": "image", "src": "/i.png", "alt": "A", "longDescription": description});
        let link = serde_json::json!({"type": "link", "href": "/u", "children": [{"type": "text", "value": text}, image]});
        let tree = serde_json::json!({"type": "document", "astVersion": "3.0",
            "children": [{"type": "paragraph", "children": [link]}]});
        api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default()).unwrap()
    };
    let html = api::render_diff(&tree("a"), &tree("b"), &RenderOptions::default()).unwrap();
    let expected = format!(
        "<p><a href=\"/u\">{}{}<img src=\"/i.png\" alt=\"A\"></a></p>\n<p>\u{20ac}\u{20ac}</p>",
        del("a"),
        ins("b")
    );
    assert_eq!(html, expected);
}

/// DR-044
#[test]
fn a_note_and_a_glossary_term_in_a_changed_link_keep_their_targets() {
    let mut host = api::Carve::new();
    for name in ["carve.glossary", "carve.term"] {
        let options = api::StandardOptions::new().with_renderer(true);
        host.enable_standard(name.parse().unwrap(), options)
            .unwrap();
    }
    let tail = "\n\n[^1]: n\n\n::: glossary\n:: API\n: An.\n:::\n";
    let opts = RenderOptions::default();
    let parse = |link: &str| {
        host.parse(&format!("{link}{tail}"), &opts.parse_options())
            .unwrap()
    };
    let html = host
        .render_diff(
            &parse("[l x[^1] :term[API]](/v)"),
            &parse("[l n x[^1] :term[API]](/v)"),
            &opts,
        )
        .unwrap();
    let expected = format!(
        "<p><a href=\"/v\">l {}x <a href=\"#gloss-API\" class=\"term\">API</a></a>{MARK}</p>",
        ins("n ")
    );
    assert!(html.starts_with(&expected), "{html}");
}
