//! Imports whose expected bytes are carve-php's: a code span beside a line that opens a block (carve#8994), escapes
//! beside a loss (carve#8911) and the braced form of a pair (carve#8993, carve#9009).

use carve::api::{self, Carve, FormatOptions, ImportOptions};

const CAPTION: &str = "structure-unspellable@/children/0/caption";

/// The source of `html` and its losses with their paths. The second `fmt` keeps the source (C2-W-166).
fn import(html: &str) -> (String, Vec<String>) {
    let imported = api::import_document(html, &ImportOptions::default()).unwrap();
    let again = Carve::new()
        .format(&imported.source, &FormatOptions::default())
        .unwrap();
    assert_eq!(again, imported.source, "{html}");
    let losses = imported.diagnostics.iter();
    let losses = losses.filter(|entry| entry.code.as_str().ends_with("-unspellable"));
    let losses = losses.map(|entry| {
        let path = entry.path.as_deref().unwrap_or_default();
        format!("{}@{path}", entry.code.as_str())
    });
    (imported.source, losses.collect())
}

#[test]
fn a_code_span_keeps_its_place_where_a_line_of_it_would_open_a_block() {
    for (code, expected) in [
        // C2-I-016: the space in place of the first line feed is the padding of the span.
        ("\r```\r", "` ```\n`\n"),
        ("\r````\r", "` ````\n`\n"),
        ("\r```\rz", "` ```\nz`\n"),
        ("\r***\r", "` ***\n`\n"),
        ("a\r```\r", "`a ```\n`\n"),
        (" \r```\r", "`  ```\n`\n"),
        ("`\r```\r", "`` ` ```\n``\n"),
    ] {
        let (source, losses) = import(&format!("<p><code>{code}</code>\r</p>"));
        assert_eq!(source, expected, "{code:?}");
        assert_eq!(
            losses,
            ["field-unspellable@/children/0/children/0/value"],
            "{code:?}"
        );
    }
}

#[test]
fn a_lost_caption_keeps_the_escapes_of_a_reported_kind() {
    for (text, expected) in [
        (
            "*a* <a href=\"u\">l</a>*<a href=\"u\">m</a>",
            "> \\*a* [l](u)\\*[m](u)\n",
        ),
        ("{=a=} x {=b", "> \\{\\=a=} x \\{=b\n"),
        ("[a](b) c [d] e", "> \\[a](b) c \\[d] e\n"),
    ] {
        for caption in ["", "\n  ", "<br>"] {
            let html = format!(
                "<figure><blockquote><p>{text}</p></blockquote><figcaption>{caption}</figcaption></figure>"
            );
            assert_eq!(import(&html), (expected.into(), vec![CAPTION.into()]));
        }
        let html = format!("<blockquote><p>{text}</p></blockquote>");
        assert_eq!(import(&html), (expected.into(), Vec::new()));
    }
}

#[test]
fn the_figure_of_the_ticket_escapes_the_star_behind_a_note() {
    let note = |n: u8| {
        format!(r##"<a id="fnref{n}" href="#fn{n}" role="doc-noteref"><sup>{n}</sup></a>"##)
    };
    let item = |n: u8| {
        format!(r##"<li id="fn{n}"><p>note<a href="#fnref{n}" role="doc-backlink">↩</a></p></li>"##)
    };
    let link = "<a href=\"https://a.b\">https://a.b</a>";
    let html = format!(
        "<figure><blockquote><p><span id=\"i\">s</span>{}{link}*<sub>s</sub>\nx@u@u*{}*{link}{link}</p></blockquote>\
         <figcaption>\n  </figcaption></figure>\
         <section role=\"doc-endnotes\"><hr><ol>{}{}</ol></section>",
        note(1),
        note(2),
        item(1),
        item(2),
    );
    let expected = "> [s]{#i}[^1][https://a.b](https://a.b)\\*{,s,}\n\
        > x@u@u*[^2]\\*[https://a.b](https://a.b)[https://a.b](https://a.b)\n\n\
        [^1]: note\n\n[^2]: note\n";
    assert_eq!(import(&html), (expected.into(), vec![CAPTION.into()]));
}

#[test]
fn a_lost_node_in_the_paragraph_keeps_the_escapes_of_a_reported_kind() {
    let (source, _) =
        import("<p>*a* <a href=\"u\">l</a>*<a href=\"u\">m</a> <ruby>x<rt>y</rt></ruby></p>");
    assert_eq!(source, "\\*a* [l](u)\\*[m](u) x(y)\n");
    // Without the second backslash the text between the backticks became a code span.
    let (source, _) = import("<p>$`a` $b <code>a\n\nb</code></p>");
    assert_eq!(source, "$\\`a\\` $b `a  b`\n");
}

#[test]
fn an_emphasis_whose_text_pairs_with_its_mark_is_braced() {
    for (html, expected) in [
        (
            "/a/ and/or <em>b\n/a</em> and/or /b",
            "\\/a/ and/or {/b\n\\/a/} and/or \\/b\n",
        ),
        ("<em>b<br>/a</em>", "{/b\\\n/a/}\n"),
        ("<em>b <a href=\"u\">x</a>/a</em>", "{/b [x](u)/a/}\n"),
        ("<em>b <sub>x</sub>/a</em>", "{/b {,x,}/a/}\n"),
        ("<strong>b\n*a</strong>", "{*b\n*a*}\n"),
        ("<strong>b<br>*}</strong>", "{*b\\\n\\*}*}\n"),
        ("<em>b\n/ a</em>", "/b\n/ a/\n"),
        ("<em>b\n//a</em>", "/b\n//a/\n"),
    ] {
        let (source, losses) = import(&format!("<p>{html}</p>\n"));
        assert_eq!(source, expected, "{html}");
        assert!(losses.is_empty(), "{html}: {losses:?}");
    }
    let (source, _) = import("<p><em>b <ruby>x<rt>y</rt></ruby>/ a</em></p>");
    assert_eq!(source, "{/b x(y)/ a/}\n");
    // The mark before the brace takes a backslash in a ruby, so it does not end the braces.
    let (source, _) = import("<p><strong>b<br>*a<ruby>x<rt>*}</rt></ruby></strong></p>");
    assert_eq!(source, "{*b\\\n*ax(\\*})*}\n");
}

/// C2-W-069, C2-W-088: the line of a pipe opens no row, so the strong reads on past its closer and takes the braces.
#[test]
fn a_strong_that_ends_in_a_lone_pipe_is_braced() {
    let braced = "{*\\[\n\\{\\.x\\}\n\\|*}\\[\\^\\{\\]\\|\\|\n";
    for (code, written) in [("<code>\nx</code>", "`\nx`"), ("", "")] {
        let html = format!("<p>{code}<strong>[\n{{.x}}\n|</strong>[^{{]||</p>");
        assert_eq!(import(&html), (format!("{written}{braced}"), Vec::new()));
    }
}

/// carve-rs#6505: a trial escape that the second `fmt` does not write goes again.
#[test]
fn the_text_behind_a_braced_emphasis_keeps_no_needless_escape() {
    for (html, expected) in [
        ("*<em>b<br>/}</em><sup>*</sup>}", "\\*{/b\\\n\\/}/}{^*^}}\n"),
        (
            "*<em>b<br>/}</em><del>*</del>/}",
            "\\*{/b\\\n\\/}/}{-*-}/}\n",
        ),
    ] {
        assert_eq!(
            import(&format!("<p>{html}</p>")),
            (expected.into(), Vec::new())
        );
    }
}

/// The brace before a mark in a ruby takes a backslash, so it opens nothing in the braces around it.
#[test]
fn a_brace_before_a_mark_in_a_ruby_keeps_the_pair_whole() {
    for (html, expected) in [
        (
            "<b><ruby>x*<rt>{*</rt></ruby></b> end",
            "{*x*(\\{*)*} end\n",
        ),
        (
            "see <em><ruby>km/h<rt>{/x</rt></ruby></em> end",
            "see {/km/h(\\{/x)/} end\n",
        ),
    ] {
        assert_eq!(import(&format!("<p>{html}</p>")).0, expected, "{html}");
    }
}

/// The ruby is lost, and its text between backticks ends no braces.
#[test]
fn a_mark_between_backticks_in_a_ruby_keeps_the_braces() {
    let html = "<p><b><ruby>a*b<rt>`*}`</rt></ruby></b>}</p>";
    let imported = api::import_document(html, &ImportOptions::default()).unwrap();
    assert_eq!(imported.source, "{*a*b(\\`\\*}`)*}}\n");
}

/// A backslash or a backtick of a ruby takes a backslash, so it joins with no code span or link behind it.
#[test]
fn a_sign_in_a_ruby_hides_no_neighbor() {
    for (html, expected) in [
        (
            "<ruby>\\<a href=\"u\">*}</a><rt>*x</rt></ruby>",
            "{*\\\\[*}](u)(*x)*}\n",
        ),
        (
            "<ruby>``<code>`*}</code><rt>*x</rt></ruby>",
            "{*\\`\\``` `*}``(*x)*}\n",
        ),
        (
            "<ruby>``<rt>*x</rt></ruby><code>`*}</code>",
            "{*\\`\\`(*x)`` `*}``*}\n",
        ),
        (
            "<ruby>\\<code>*}</code><rt>*x</rt></ruby>",
            "{*\\\\`*}`(*x)*}\n",
        ),
        (
            "<ruby>`a*b<rt>c</rt></ruby><code>*}</code>",
            "{*\\`a*b(c)`*}`*}\n",
        ),
    ] {
        let (source, losses) = import(&format!("<p><b>{html}</b></p>"));
        assert_eq!(source, expected, "{html}");
        assert_eq!(losses.len(), 1, "{html}: {losses:?}");
    }
}
