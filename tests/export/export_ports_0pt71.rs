//! Export ports of carve-js 9cb0a71d, 3331734c, 2ae949c7 and e9dcd0bc
//! (carve#7143, #7144, #7146, #7147, #7068, #7145, #7148, #7175).

use carve::api::{self, RenderOptions};
use carve::export::{self, ExportOptions};
use carve::options::HeadingIds;

fn tree(source: &str, heading_ids: HeadingIds) -> api::Tree {
    let options = {
        let mut value = RenderOptions::default();
        value.heading_ids = heading_ids;
        value
    };
    api::parse(source, &options.parse_options()).unwrap()
}

fn md(source: &str) -> String {
    md_with(source, true)
}

fn md_with(source: &str, smart_typography: bool) -> String {
    let options = {
        let mut value = ExportOptions::default();
        value.smart_typography = smart_typography;
        value
    };
    export::to_markdown(&tree(source, HeadingIds::KeepCase), &options)
        .unwrap()
        .output
}

fn plain(tree: &api::Tree) -> String {
    export::to_plain_text(tree, &ExportOptions::default())
        .unwrap()
        .output
}

#[test]
fn heading_fragments_are_github_slugs_7143() {
    assert_eq!(
        md("# It's here\n\nSee </#It-s-here>.\n"),
        "# It’s here\n\nSee [It’s here](#its-here).\n"
    );
    for (heading, slug) in [
        ("Q&A: v1.2 (beta)", "qa-v12-beta"),
        ("Q&A", "qa"),
        ("a <https://e.com> b", "a-httpsecom-b"),
        ("A\tB", "ab"),
        ("snake_case word", "snake_case-word"),
        ("C++ & C#", "c--c"),
        ("emoji :smile: here", "emoji--here"),
        ("Ünïcödé Straße", "ünïcödé-straße"),
    ] {
        for smart in [true, false] {
            let out = md_with(&format!("{{#t}}\n# {heading}\n\n[x](#t)\n"), smart);
            assert!(out.contains(&format!("[x](#{slug})")), "{heading}: {out}");
        }
    }
    assert!(md_with("{#t}\n# a -- b\n\n[x](#t)\n", true).contains("# a – b\n\n[x](#a--b)"));
    assert!(md_with("{#t}\n# a -- b\n\n[x](#t)\n", false).contains("# a -- b\n\n[x](#a----b)"));
    assert!(
        md("{#t}\n## Q&A\n\n{#u}\n## Q&A\n\n[a](#t) [b](#u)\n").contains("[a](#qa) [b](#qa-1)")
    );
}

#[test]
fn a_title_attribute_is_the_markdown_title_7144() {
    assert_eq!(
        md("[w](u){title=\"t\"} and ![a](i.png){title=\"t\"}\n"),
        "[w](u \"t\") and ![a](i.png \"t\")\n"
    );
    assert_eq!(
        md("{^a [w](u){title=\"t\"} b^}\n"),
        "<sup>a [w](u \"t\") b</sup>\n"
    );
    assert_eq!(
        md("[w](u){title=\"a \\\"q\\\" b\"}\n"),
        "[w](u \"a \\\"q\\\" b\")\n"
    );
    assert_eq!(
        md("[w](u \"inline\"){title=\"t\"}\n"),
        "[w](u \"inline\")\n"
    );
    assert!(md("[w][r]{title=\"t\"}\n\n[r]: u \"def\"\n").contains("\"def\""));
}

#[test]
fn a_headerless_table_keeps_its_alignment_7146() {
    assert_eq!(
        md("| a |{>} 9  |\n| b |{>} 10 |\n"),
        "|  |  |\n| --- | ---: |\n| a | 9 |\n| b | 10 |\n"
    );
    assert_eq!(md("|{<} a |\n|{>} b |\n"), "|  |\n| :--- |\n| a |\n| b |\n");
    assert_eq!(
        md("| a | b |\n|{~} c |{>} d |\n"),
        "|  |  |\n| :---: | ---: |\n| a | b |\n| c | d |\n"
    );
    assert_eq!(
        md("|= h |= i |\n|{>} a | 9 |\n"),
        "| h | i |\n| --- | --- |\n| a | 9 |\n"
    );
}

#[test]
fn a_list_after_a_flattened_container_takes_the_other_marker_7147() {
    for (source, expected) in [
        ("::: note\n- a\n:::\n\n- b\n", "- a\n\n* b\n"),
        ("::: warning\n1. a\n:::\n\n1. b\n", "1. a\n\n1) b\n"),
        (":: t\n: - a\n\n- b\n", "**t**\n\n- a\n\n* b\n"),
        ("- a\n\n::: note\n- b\n:::\n", "- a\n\n* b\n"),
        ("::: note\n- a\n:::\n\n::: tip\n- b\n:::\n", "- a\n\n* b\n"),
        (
            "::: note\n- a\n\npara\n:::\n\n- b\n",
            "- a\n\npara\n\n- b\n",
        ),
        (
            "- x\n\n  ::: note\n  - a\n  :::\n\n  - b\n",
            "- x\n  - a\n  * b\n",
        ),
    ] {
        assert_eq!(md(source), expected, "{source:?}");
    }
}

#[test]
fn text_gfm_would_autolink_is_escaped_7068() {
    for (source, expected) in [
        (
            "https://example.com www.example.com\n",
            "https\\://example.com www\\.example.com\n",
        ),
        (
            "See https://x.io and www.y.org\n",
            "See https\\://x.io and www\\.y.org\n",
        ),
        ("[w]{.a}[ww.x.org]{.b}\n", "www\\.x.org\n"),
        ("ftp://x.y HTTP://A.B\n", "ftp\\://x.y HTTP\\://A.B\n"),
        ("a@b.co\n", "a<!---->@b.co\n"),
        ("# www.x.org\n", "# www\\.x.org\n"),
        ("- https://x.io\n", "- https\\://x.io\n"),
        (
            "| www.x | a@b.co |\n",
            "|  |  |\n| --- | --- |\n| www\\.x | a<!---->@b.co |\n",
        ),
        ("text[^1]\n\n[^1]: www.x\n", "text[^1]\n\n[^1]: www\\.x\n"),
        ("::: |\nwww.x a@b.co\n:::\n", "www\\.x a<!---->@b.co\n"),
    ] {
        assert_eq!(md(source), expected, "{source:?}");
    }
    for (source, expected) in [
        (
            "xhttps://a.b awww.x 1www.x\n",
            "xhttps://a.b awww.x 1www.x\n",
        ),
        ("[www.x](u) www.y\n", "[www.x](u) www\\.y\n"),
        ("`www.x` www.y\n", "`www.x` www\\.y\n"),
        ("{/www/}.x\n", "*www*.x\n"),
        (":https://ex.org\n", ":https://ex.org\n"),
        ("a@b\n", "a@b\n"),
        ("@b.co\n", "@b.co\n"),
        ("WWW.x.org\n", "WWW.x.org\n"),
    ] {
        assert_eq!(md(source), expected, "{source:?}");
    }
}

#[test]
fn an_unresolved_reference_keeps_its_attribute_run_7145() {
    let source = "See [a][]{.c} and ![b][]{.c}.\n";
    assert_eq!(
        plain(&tree(source, HeadingIds::KeepCase)),
        "See [a][]{.c} and ![b][]{.c}.\n"
    );
    assert_eq!(md(source), "See [a\\][\\]{.c} and ![b\\][\\]{.c}.\n");
    let forms = tree(
        "[t][k]{.a #i k=\"x y\"} [s][]{#j} ![alt][k]{k=v}\n",
        HeadingIds::KeepCase,
    );
    assert_eq!(
        plain(&forms),
        "[t][k]{#i .a k=\"x y\"} [s][]{#j} ![alt][k]{k=v}\n"
    );
    assert_eq!(
        export::to_markdown(&forms, &ExportOptions::default())
            .unwrap()
            .output,
        "[t\\][k\\]{#i .a k=\"x y\"} [s\\][\\]{#j} ![alt\\][k\\]{k=v}\n"
    );
}

#[test]
fn cross_references_follow_the_heading_ids_of_the_parse_7148() {
    let source = "# Getting Started\n\nSee </#Getting-Started>.\n";
    let lower = tree(source, HeadingIds::Lower);
    assert_eq!(
        export::to_markdown(&lower, &ExportOptions::default())
            .unwrap()
            .output,
        "# Getting Started\n\nSee </#Getting-Started>.\n"
    );
    assert!(plain(&lower).contains("\nSee </#Getting-Started>.\n"));
    let named = tree(
        "# Getting Started\n\nSee </#getting-started>.\n",
        HeadingIds::Lower,
    );
    assert_eq!(plain(&named), "Getting Started\n\nSee Getting Started.\n");
    assert_eq!(
        plain(&tree(source, HeadingIds::Off)),
        "Getting Started\n\nSee </#Getting-Started>.\n"
    );
    let snippet = "{$v}: Big Name\n\n# Go {{ $v }}\n\nSee </#Go-Big-Name> and </#go-big-name>.\n";
    assert!(
        plain(&tree(snippet, HeadingIds::KeepCase))
            .contains("\nSee Go Big Name and </#go-big-name>.\n")
    );
    assert!(
        plain(&tree(snippet, HeadingIds::Lower))
            .contains("\nSee </#Go-Big-Name> and Go Big Name.\n")
    );
}

#[test]
fn snippet_heading_ids_follow_the_value_of_the_parse_7175() {
    let source = "{$v}: Big Name\n\n# go {{ $v }}\n\nSee </#go-Big-Name> and </#go-big-name>.\n";
    let lower = tree(source, HeadingIds::Lower);
    assert!(plain(&lower).contains("\nSee </#go-Big-Name> and go Big Name.\n"));
    assert!(
        export::to_markdown(&lower, &ExportOptions::default())
            .unwrap()
            .output
            .contains("\nSee </#go-Big-Name> and [go Big Name](#go-big-name).\n")
    );
    assert!(
        plain(&tree(source, HeadingIds::KeepCase))
            .contains("\nSee go Big Name and </#go-big-name>.\n")
    );
}
