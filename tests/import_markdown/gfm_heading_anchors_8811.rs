//! A fragment that is the GitHub anchor of a heading takes the id of that heading (carve#8811).

use carve::api::{Carve, ImportFormat, ImportOptions, Imported};

fn imported(input: &str) -> Imported {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
        .unwrap()
}

#[test]
fn a_repeated_heading_is_found_and_reported() {
    let result = imported("# X\n\n# X\n\n[a](#x) [b](#x-1)\n");
    assert_eq!(result.source, "= X\n\n= X\n\n[a](#X) [b](#X-2)\n");
    let messages: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|entry| entry.code == "link-fragment-case-rewritten")
        .map(|entry| entry.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "Rewrote link fragment #x to #X, the one heading id it matches without regard to case.",
            "Rewrote link fragment #x-1 to #X-2, the id of the heading with that GitHub anchor.",
        ]
    );
}

#[test]
fn anchors_follow_the_numbering_and_the_text_of_github() {
    for (input, links) in [
        (
            "# X\n\n# X\n\n# X\n\n[a](#x) [b](#x-1) [c](#x-2)\n",
            "[a](#X) [b](#X-2) [c](#X-3)",
        ),
        (
            "# X\n\n# X\n\n# X-1\n\n[a](#x-1) [b](#x-1-1)\n",
            "[a](#X-2) [b](#X-1)",
        ),
        (
            "# X\n\n# X-1\n\n# X\n\n[a](#x-1) [b](#x-2)\n",
            "[a](#X-1) [b](#X-2)",
        ),
        (
            "# x\n\n# x\n\n# x-1\n\n[a](#x-1) [b](#x-1-1)\n",
            "[a](#x-1) [b](#x-1)",
        ),
        (
            "# X\n\n# X\n\n<a id=\"x-1\"></a>\n\n[b](#x-1)\n",
            "[b](#x-1)",
        ),
        (
            "# v1.2 `a.b` [Li.nk](u)\n\n[x](#v12-ab-link)\n",
            "[x](#v1-2-a-b-Li-nk)",
        ),
        (
            "# 🚀 Über uns!\n\n# 🚀 Über uns!\n\n[x](#-über-uns) [y](#-%C3%BCber-uns-1)\n",
            "[x](#🚀-Über-uns) [y](#🚀-Über-uns-2)",
        ),
        ("# ![l](a.png) Title\n\n[x](#-title)\n", "[x](#l-Title)"),
        ("> # X\n\n- # X\n\n[b](#x-1)\n", "[b](#X-2)"),
        (
            "<h1>X</h1>\n\n# X\n\n# X\n\n[b](#x-1) [c](#x-2)\n",
            "[b](#X) [c](#X-2)",
        ),
        ("<h1> X </h1>\n\n# X\n\n# X\n\n[b](#x-1)\n", "[b](#X-2)"),
        (
            "<a id=\"t\"><h1>X</h1></a>\n\n# X\n\n# X\n\n[b](#x-1)\n",
            "[b](#X)",
        ),
        ("<h2>\n\n    d\n\n</h2>\n\n# d\n\n[b](#d-1)\n", "[b](#d)"),
        ("<h1>a&#150;</h1>\n\n# a\n\n[b](#a-1)\n", "[b](#a)"),
        ("<h1>&#0;a</h1>\n\n# a\n\n[b](#a-1)\n", "[b](#a)"),
        ("# e!\u{301}\n\n[b](#\u{e9})\n", "[b](#e-\u{301})"),
        (
            "<div>\n<h1\u{a0}>a</h1><h1\u{b}>a</h1>\n</div>\n\n# a\n\n[b](#a-1)\n",
            "[b](#a-1)",
        ),
        ("| <h1>&#88;</h1> |\n|---|\n\n# X\n\n[b](#x-1)\n", "[b](#X)"),
        (
            "<h1 title=\"a>b\">\n\nX <!-- <h2>c</h2> -->\n\n</h1>\n\n# X\n\n# X\n\n[b](#x-1)\n",
            "[b](#X-2)",
        ),
        ("<h1><p>X</p></h1>\n\n# X\n\n# X\n\n[b](#x-1)\n", "[b](#X)"),
        (
            "# J\u{30c}\n\n# J\u{30c}\n\n[b](#\u{1f0}-1)\n",
            "[b](#J\u{30c}-2)",
        ),
        ("# X\n\n# X\n\n[a][r]\n\n[r]: #x-1\n", "[r]: #X-2"),
        (
            "# Foo\n\n# FOO\n\n[a](#foo) [b](#foo-1)\n",
            "[a](#foo) [b](#FOO)",
        ),
    ] {
        let source = imported(input).source;
        assert_eq!(
            source.trim_end().rsplit("\n\n").next(),
            Some(links),
            "{input:?}"
        );
    }
}

#[test]
fn headings_of_notes_count_behind_those_of_the_body() {
    let source = imported("[^1]: # X\n\nq[^1]\n\n# X\n\n[b](#x-1)\n").source;
    assert!(source.contains("[b](#X-2)"), "{source}");
}

#[test]
fn a_link_to_a_heading_of_a_note_stays_where_a_note_refers_to_another() {
    let source = imported("# X\n\nq[^a]\n\n[^a]: # X\n\n    see[^c]\n\nr[^b]\n\n[^b]: # X\n\n[^c]: # X\n\n[2](#x-2) [1](#x-1)\n").source;
    assert!(source.contains("[2](#x-2) [1](#x-1)"), "{source}");
}

#[test]
fn an_html_import_keeps_its_links() {
    let html = "<h1>X</h1><h1>X</h1><p><a href=\"#x-1\">b</a></p>";
    let source = Carve::new()
        .import_document(html, &ImportOptions::new(ImportFormat::Html))
        .unwrap()
        .source;
    assert!(source.contains("[b](#x-1)"), "{source}");
}
