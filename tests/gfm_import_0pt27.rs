//! 0.1 GFM import behavior carried into the 0.2 hub (carve#7056, carve#7043,
//! carve#7101, carve#7113, carve#7114, carve#7052, carve#7039).

use carve::api::{self, Carve, ImportFormat, ImportOptions, LossOptions, Options};

fn gfm(source: &str) -> String {
    Carve::new()
        .import_from(
            source,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap_or_else(|e| panic!("{source:?}: {e}"))
        .source
}

fn html(carve: &str) -> String {
    api::render(carve, &Options::default()).unwrap()
}

/// 0.1 `src/markdown_import/tests.rs::a_typed_opener_is_frontmatter_whatever_its_content`.
#[test]
fn a_typed_frontmatter_opener_is_frontmatter() {
    for (source, expected) in [
        (
            "---toml\ntitle = \"Hi\"\n---\n\nBody.\n",
            "---toml\ntitle = \"Hi\"\n---\n\nBody.\n",
        ),
        (
            "--- toml\ntitle = \"Hi\"\n---\n\nBody.\n",
            "---toml\ntitle = \"Hi\"\n---\n\nBody.\n",
        ),
        (
            "---toml\n[table]\ntitle = \"Hi\"\n---\n\nBody.\n",
            "---toml\n[table]\ntitle = \"Hi\"\n---\n\nBody.\n",
        ),
        (
            "---json\n{\"a\": 1}\n---\n\nBody.\n",
            "---json\n{\"a\": 1}\n---\n\nBody.\n",
        ),
        ("---toml\n---\n\nBody.\n", "---toml\n---\n\nBody.\n"),
        ("---yaml\nFoo\n---  \n\nBody.\n", "---\nFoo\n---\n\nBody.\n"),
    ] {
        let imported = gfm(source);
        assert_eq!(imported, expected, "{source:?}");
        assert_eq!(html(&imported), "<p>Body.</p>", "{source:?}");
    }
}

/// carve#7197: GFM and Markdown import share the 0.1 supported-name list.
/// The former ---neon assertion was a lag row against the JS import oracle.
#[test]
fn unsupported_typed_frontmatter_names_stay_markdown() {
    let host = Carve::new();
    for format in [ImportFormat::Gfm, ImportFormat::Markdown] {
        for opener in ["---1", "---a", "--- a", "---JSON", "---ini", "---yaml2"] {
            let source = format!("{opener}\n\n---\n");
            let imported = host
                .import_from(
                    &source,
                    format,
                    &ImportOptions::default(),
                    &LossOptions::default(),
                )
                .unwrap();
            if opener == "---1" {
                assert_eq!(imported.source, "-\\--1\n\n***\n", "{format:?}");
            }
            assert_eq!(html(&imported.source), format!("<p>{opener}</p>\n<hr>"));
        }
        let source = "---neon\n- one\n---\n\nBody.\n";
        let imported = host
            .import_from(
                source,
                format,
                &ImportOptions::default(),
                &LossOptions::default(),
            )
            .unwrap();
        assert_eq!(imported.source, "-\\--neon\n\n- one\n\n***\n\nBody.\n");
    }
}

#[test]
fn supported_typed_frontmatter_names_use_the_markdown_extension_assessment() {
    for name in ["yaml", "toml", "json"] {
        for gap in ["", " "] {
            let source = format!("---{gap}{name}\nk: v\n---\n");
            let imported = Carve::new()
                .import_from(
                    &source,
                    ImportFormat::Gfm,
                    &ImportOptions::default(),
                    &LossOptions::default(),
                )
                .unwrap();
            assert_eq!(html(&imported.source), "", "{source:?}");
            assert!(
                imported
                    .diagnostics
                    .iter()
                    .any(|entry| entry.code == "markdown-yaml"),
                "{source:?}"
            );
        }
    }
}

/// 0.1 `src/markdown_import/destination_encoding_tests.rs` and the carve-js 0.1.17
/// destination tests named on carve#7043: an authored destination keeps its
/// characters; only whitespace and control characters are encoded.
#[test]
fn authored_destinations_are_not_re_encoded() {
    for (source, expected) in [
        ("[x](<é/中?q=a&b=c>)", "[x](é/中?q=a&b=c)"),
        (
            "[a](/ü.png) and ![b](/ü.png) and [c](/%C3%BC)",
            "[a](/ü.png) and ![b](/ü.png) and [c](/%C3%BC)",
        ),
        ("[a](/ü[x].png?q=ö#über)", "[a](/ü[x].png?q=ö#über)"),
        ("[a](https://bücher.de/ö)", "[a](https://bücher.de/ö)"),
        (r"[x](/a[b]c%25\)d)", r"[x](/a[b]c%25\)d)"),
        ("[x](/x]y[z%)", "[x](/x]y[z%)"),
        ("[u]( \"t\")", "[u](\"t\")"),
        ("[x](http://u/[a])", "[x](http://u/[a])"),
        ("[x](http://u/BT|<>)", "[x](http://u/BT|<>)"),
        ("[x](<u-}>)", "[x](u-})"),
        (
            r"<https://x/\BTaBT>",
            r"[https://x/\\\BTa\BT](https://x/\BTaBT)",
        ),
        ("[x](a%zz)", "[x](a%zz)"),
        ("[x](<a b>)", "[x](a%20b)"),
        ("[x](<é b>)", "[x](é%20b)"),
        ("a ![x](<a b>)", "a ![x](a%20b)"),
        ("[x](<a'b>)", "[x](a'b)"),
    ] {
        let (source, expected) = (source.replace("BT", "`"), expected.replace("BT", "`"));
        assert_eq!(gfm(&source).trim_end(), expected, "{source:?}");
    }
}

/// carve-js 0.1.17 `test/markdown-table-backslash-runs.test.ts`: cmark-gfm drops
/// one backslash before a table pipe whatever the run length.
#[test]
fn a_table_pipe_drops_one_backslash_at_every_run_length() {
    for (cell, expected) in [
        (r"x\|y", r"x\|y"),
        (r"x\\|y", r"x\|y"),
        (r"x\\\|y", r"x\\\|y"),
        (r"x\\\\|y", r"x\\\|y"),
        (r"x\\\\\\|y", r"x\\\\\|y"),
        ("`x\\\\|y`", "`x\\|y`"),
        ("`x\\\\\\\\|y`", "`x\\\\\\|y`"),
        (r"[l](https://e.com/a\\|b)", "[l](https://e.com/a%7Cb)"),
        (
            r"<https://e.com/a\\|b>",
            r"[https://e.com/a\\\|b](https://e.com/a\%7Cb)",
        ),
        (
            r"https://e.com/a\\\\|b",
            r"[https://e.com/a\\\\\\\|b](https://e.com/a\\\\\%7Cb)",
        ),
    ] {
        for (source, written) in [
            (
                format!("| {cell} | z |\n|---|---|\n"),
                format!("|= {expected} |= z |\n"),
            ),
            (
                format!("| a | b |\n|---|---|\n| {cell} | z |\n"),
                format!("|= a |= b |\n| {expected} | z |\n"),
            ),
        ] {
            assert_eq!(gfm(&source), written, "{source:?}");
        }
    }
    assert_eq!(
        html(&gfm("| x\\\\|y | z |\n|---|---|\n")),
        "<table>\n  <thead>\n    <tr><th scope=\"col\">x|y</th><th scope=\"col\">z</th></tr>\n  </thead>\n</table>"
    );
}

/// carve-js 0.1.17 `test/markdown-autolink-escapes.test.ts`: an escaped plus keeps
/// the email link, between literal angle brackets.
#[test]
fn an_escaped_plus_email_keeps_its_link() {
    for (source, expected) in [
        (
            r"<foo\+@bar.example.com>",
            r"<[foo+\@bar.example.com](mailto:foo+@bar.example.com)>",
        ),
        (r"a <x\+y@b.co> b", r"a <[x+y@b.co](mailto:x+y@b.co)> b"),
        (r"\<x\+y@b.co>", r"<[x+y@b.co](mailto:x+y@b.co)>"),
        (r"`<x\+y@b.co>`", r"`<x\+y@b.co>`"),
        (r"<x\+y@-b.co>", r"<[x+y@-b.co](mailto:x+y@-b.co)>"),
    ] {
        assert_eq!(gfm(source).trim_end(), expected, "{source:?}");
    }
    assert_eq!(
        html(&gfm("<foo\\+@bar.example.com>\n")),
        "<p>&lt;<a href=\"mailto:foo+@bar.example.com\">foo+@bar.example.com</a>&gt;</p>"
    );
}

/// carve-js 0.1.17 `test/image-alt-escapes.test.ts`, "keeps authored footnote text
/// in an image scalar": the alt keeps the footnote-shaped text.
#[test]
fn image_alt_keeps_footnote_shaped_text() {
    for (source, expected) in [
        (
            "![x [^a|b]][i]\n\n[i]: /i\n[^a|b]: Note.\n",
            "![x [^a|b]][i]\n\n[^a|b]: Note.\n\n[i]: /i\n",
        ),
        (
            "![x [^n] y [^n]](/i)\n\n[^n]: Note.\n",
            "![x [^n] y [^n]](/i)\n\n[^n]: Note.\n",
        ),
        (
            "![x [^n]](/i) and text[^n]\n\n[^n]: Note.\n",
            "![x [^n]](/i) and text[^n]\n\n[^n]: Note.\n",
        ),
    ] {
        assert_eq!(gfm(source), expected, "{source:?}");
    }
    assert_eq!(
        html(&gfm("![x [^a|b]][i]\n\n[i]: /i\n[^a|b]: Note.\n")),
        "<img src=\"/i\" alt=\"x [^a|b]\">"
    );
}

/// carve-js 0.1.17 `test/markdown-import-quote-depth.test.ts`: 201 quote marks
/// import as 200 quotes and a paragraph that holds the last mark.
#[test]
fn a_quote_past_the_block_depth_cap_keeps_its_mark_as_text() {
    let source = format!("{} x\n", ">".repeat(201));
    let imported = gfm(&source);
    assert_eq!(imported, format!("{}x\n", "> ".repeat(201)));
    let rendered = html(&imported);
    assert_eq!(rendered.matches("<blockquote>").count(), 200);
    assert!(rendered.contains("<p>&gt; x</p>"), "{rendered}");
    for (source, expected) in [
        (
            format!("{} x\n", ">".repeat(203)),
            format!("{}x\n", "> ".repeat(203)),
        ),
        (
            format!("- {} x\n", ">".repeat(199)),
            format!("- {}x\n", "> ".repeat(199)),
        ),
        (
            format!("{} x\ny\n", ">".repeat(201)),
            format!("{}x\n{}y\n", "> ".repeat(201), "> ".repeat(200)),
        ),
        (
            format!("- [ ] a\n  {} x\n", ">".repeat(199)),
            format!("- [ ] a\n\n  {}x\n", "> ".repeat(199)),
        ),
    ] {
        assert_eq!(gfm(&source), expected, "{source:?}");
    }
}

/// carve-js 0.2 `gfm-email-escapes.ts`, the reading carve-php ports: every email literal that holds
/// an escaped plus keeps its link, bracketed or bare (carve#7113).
#[test]
fn a_bare_escaped_plus_email_keeps_its_link() {
    for (source, expected) in [
        (
            "foo\\+@bar.example.com\n",
            "[foo+\\@bar.example.com](mailto:foo+@bar.example.com)\n",
        ),
        (
            "x\\+y\\+z@bar.example.com\n",
            "[x+y+z@bar.example.com](mailto:x+y+z@bar.example.com)\n",
        ),
        (
            "see foo\\+bar@x.com now\n",
            "see [foo+bar@x.com](mailto:foo+bar@x.com) now\n",
        ),
        ("a\\.b\\+c@x.com\n", "[a.b+c@x.com](mailto:a.b+c@x.com)\n"),
        ("\\_a\\+b@x.com\n", "[_a+b@x.com](mailto:_a+b@x.com)\n"),
        ("/a\\+b@c.de\n", "/[a+b@c.de](mailto:a+b@c.de)\n"),
        ("*foo\\+@x.com*\n", "/[foo+\\@x.com](mailto:foo+@x.com)/\n"),
        (
            "<x foo\\+@x.com>\n",
            "<x [foo+\\@x.com](mailto:foo+@x.com)>\n",
        ),
        ("- a\\+b@x.com\n", "- [a+b@x.com](mailto:a+b@x.com)\n"),
        (
            "| a\\+b@x.com | z |\n|---|---|\n",
            "|= [a+b@x.com](mailto:a+b@x.com) |= z |\n",
        ),
        ("[x a\\+@b.cd](/u)\n", "[x a+\\@b.cd](/u)\n"),
        ("`foo\\+@x.com`\n", "`foo\\+@x.com`\n"),
    ] {
        assert_eq!(gfm(source), expected, "{source:?}");
    }
}

/// carve-js `spelledAsAutolink`: an angle autolink with a backslash, a backtick or `](` in its
/// text, or an escape that stops it being one, keeps the link form.
#[test]
fn an_autolink_carve_cannot_spell_stays_a_link() {
    for (source, expected) in [
        ("<https://x/a\\b>\n", "[https://x/a\\b](https://x/a\\b)\n"),
        ("<https://x/`a`>\n", "[https://x/\\`a\\`](https://x/`a`)\n"),
        (
            "<https://x/a](b>\n",
            "[https://x/a\\](b](https://x/a%5D\\(b)\n",
        ),
        ("<https://x/a>\n", "<https://x/a>\n"),
        ("<foo@bar.com>\n", "<foo@bar.com>\n"),
        (
            "| <https://e.com/a\\\\|b> | z |\n|---|---|\n",
            "|= [https://e.com/a\\\\\\|b](https://e.com/a\\%7Cb) |= z |\n",
        ),
    ] {
        assert_eq!(gfm(source), expected, "{source:?}");
    }
}

/// A definition destination with a space keeps its reference form; the space is encoded
/// as in carve-js (carve#7043).
#[test]
fn a_reference_definition_keeps_an_encoded_space() {
    for (source, expected) in [
        ("[x][r]\n\n[r]: <é b>\n", "[x][r]\n\n[r]: é%20b\n"),
        ("- [x][r]\n\n[r]: <a\tb>\n", "- [x][r]\n\n[r]: a%09b\n"),
        ("[x](<a\u{a0}b>)\n", "[x](a\u{a0}b)\n"),
        (
            r"[x][r]

[r]: <a\\\\|b>
",
            r"[x][r]

[r]: a\\\|b
",
        ),
    ] {
        assert_eq!(gfm(source), expected, "{source:?}");
    }
}

/// 0.1.18 PHP case `F1` of `AMarkdownDestinationKeepsWhatCarveReadsLiterallyTest.php` (carve#7039).
#[test]
fn an_autolink_in_link_text_keeps_the_outer_link() {
    for (source, expected) in [
        (
            "[x <https://e.com/a]b> y](/u)\n",
            "[x https://e.com/a\\]b y](/u)\n",
        ),
        ("[<foo@bar.com>](/u)\n", "[foo@bar.com](/u)\n"),
        ("[<https://x/a\\b>](/u)\n", "[https://x/a\\b](/u)\n"),
    ] {
        assert_eq!(gfm(source), expected, "{source:?}");
    }
}

/// A repeated note label keeps the first definition, as cmark-gfm, carve-js and
/// 0.1.14 keep every block around it; comrak put the blocks between the two
/// definitions into the notes section.
#[test]
fn a_repeated_note_label_keeps_every_block() {
    for (source, expected) in [
        (
            "A[^n] one.\n\n[^n]: First.\n\nB[^n] two.\n\n[^n]: Second.\n\nTail paragraph.\n",
            "A[^n] one.\n\nB[^n] two.\n\nTail paragraph.\n\n[^n]: First.\n",
        ),
        (
            "a[^N] b[^n]\n\n[^n]: one\n\n[^N]: two\n\nend\n",
            "a[^n] b[^n]\n\nend\n\n[^n]: one\n",
        ),
        (
            "x[^n]\n\n[^n]: 1\n\nm\n\n[^n]: 2\n\nk\n\n[^n]: 3\n\nend\n",
            "x[^n]\n\nm\n\nk\n\nend\n\n[^n]: 1\n",
        ),
        (
            "x\n\n[^u]: one\n\n[^u]: two\n\ny\n",
            "x\n\ny\n\n[^u]: one\n",
        ),
    ] {
        assert_eq!(gfm(source), expected, "{source:?}");
    }
}

/// A rewrite key never reaches abbreviation definitions scanned from the source.
#[test]
fn an_abbreviation_definition_keeps_its_authored_text() {
    for (source, expected) in [
        (
            r"*[A]: x\\|y

A here
",
            r"*[A]: x\\|y

A here
",
        ),
        ("*[A]: x\\+y@b.co\n\nA here\n", "*[A]: x+y@b.co\n\nA here\n"),
    ] {
        assert_eq!(gfm(source), expected, "{source:?}");
    }
}
