//! carve#7445 and carve#7458: a GFM reference that Carve cannot spell as written does not refuse the import.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn import(source: &str, from: ImportFormat) -> String {
    Carve::new()
        .import_from(
            source,
            from,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

fn gfm(source: &str) -> String {
    import(source, ImportFormat::Gfm)
}

#[test]
fn references_to_a_reserved_label_are_inline() {
    for (input, expected) in [
        (
            "See[^my ref].\n\n[^my ref]: https://example.com\n",
            "See[\\^my ref](https://example.com).\n",
        ),
        (
            "See [^my ref][] and [text][^my ref].\n\n[^my ref]: https://example.com\n",
            "See [\\^my ref](https://example.com) and [text](https://example.com).\n",
        ),
        (
            "See[^my ref].\n\n[^my ref]: A longer note text.\n",
            "See\\[^my ref].\n\n\\[^my ref]: A longer note text.\n",
        ),
        (
            "| [^a b] | [t][^a b] |\n|---|---|\n\n[^a b]: /u \"T\"\n",
            "|= [\\^a b](/u \"T\") |= [t](/u \"T\") |\n",
        ),
        (
            "![^a b] and ![t][^a b]\n\n[^a b]: /u\n",
            "![^a b](/u) and ![t](/u)\n",
        ),
        ("\\![^a b]\n\n[^a b]: /u\n", "\\![\\^a b](/u)\n"),
        (
            "a[^n]\n\n[^n]: see [^a b]\n\n[^a b]: /u\n",
            "a[^n]\n\n[^n]: see [\\^a b](/u)\n",
        ),
        (
            "x\n\n[^n]: see [^a b]\n\n[^a b]: /u\n",
            "x\n\n[^n]: see [\\^a b](/u)\n",
        ),
        ("x\n\n[^a b]: /u\n", "x\n"),
        ("[\\^x]\n\n[\\^x]: /u\n", "[\\^x](/u)\n"),
        (
            "[^a b] and [^a b][ok]\n\n[^a b]: /u\n[ok]: /u\n",
            "[\\^a b](/u) and [\\^a b][ok]\n\n[ok]: /u\n",
        ),
        ("[^a b]\n\n[^a b]: /u \"\"\n", "[\\^a b](/u \"\")\n"),
        (
            "Thanks [@bob] and [Al][@al].\n\n[@bob]: /bob\n[@al]: /al\n",
            "Thanks [\\@bob](/bob) and [Al](/al).\n",
        ),
    ] {
        assert_eq!(gfm(input), expected, "{input:?}");
    }
}

#[test]
fn a_commonmark_label_without_a_space_is_read_the_same_way() {
    assert_eq!(
        import("[^a] [t][^a] ![^a]\n\n[^a]: /u\n", ImportFormat::Markdown),
        "[\\^a](/u) [t](/u) ![^a](/u)\n"
    );
}

#[test]
fn a_reference_whose_written_text_has_an_escape_is_written_in_full() {
    for text in [
        "What's new",
        "say \"x\"",
        "see @bob",
        "a -- b",
        "a...b",
        ":smile:",
        "a /b/ c",
    ] {
        for tail in ["", "[]"] {
            let source = gfm(&format!("See [{text}]{tail}.\n\n[{text}]: /u\n"));
            assert!(source.contains(&format!("][{text}]")), "{source}");
            let html = carve::render(&source, &carve::Options::default());
            assert!(html.contains("<a href=\"/u\">"), "{html}");
        }
    }
}

#[test]
fn text_without_an_escape_keeps_the_form() {
    let input = "[PR #12], [v1.0.0][], [foo_bar] and [C++]\n\n[PR #12]: /a\n\n[v1.0.0]: /b\n\n[foo_bar]: /c\n\n[C++]: /d\n";
    assert_eq!(gfm(input), input);
}

#[test]
fn an_image_alone_in_a_paragraph_keeps_its_form() {
    for before in ["", "> ", "- "] {
        let input = format!("{before}![logo]\n\n[logo]: /u\n");
        assert_eq!(gfm(&input), input);
    }
    let collapsed = "![logo][]\n\n[logo]: /u\n";
    assert_eq!(gfm(collapsed), collapsed);
}

#[test]
fn a_label_with_an_open_bracket_defines_nothing() {
    let source = gfm("x\n\n[[x] y]: /u\n");
    assert_eq!(source, "x\n\n[[x] y]: /u\n");
}
