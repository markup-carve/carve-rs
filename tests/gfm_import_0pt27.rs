//! 0.1 GFM import behavior carried into the 0.2 hub (carve#7056, carve#7043,
//! carve#7101, carve#7113, carve#7114, carve#7052).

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
        (
            "---neon\n- one\n---\n\nBody.\n",
            "---neon\n- one\n---\n\nBody.\n",
        ),
        ("---toml\n---\n\nBody.\n", "---toml\n---\n\nBody.\n"),
        ("---yaml\nFoo\n---  \n\nBody.\n", "---\nFoo\n---\n\nBody.\n"),
    ] {
        let imported = gfm(source);
        assert_eq!(imported, expected, "{source:?}");
        assert_eq!(html(&imported), "<p>Body.</p>", "{source:?}");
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
        (r"<x\+y@-b.co>", r"<x+[y@-b.co](mailto:y@-b.co)>"),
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
            "![x [^a|b]](/i)\n",
        ),
        (
            "![x [^n] y [^n]](/i)\n\n[^n]: Note.\n",
            "![x [^n] y [^n]](/i)\n",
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
