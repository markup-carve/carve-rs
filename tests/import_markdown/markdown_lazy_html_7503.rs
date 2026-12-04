//! carve#7503: Markdown import of a lazy line with one complete tag.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn import(source: &str, format: ImportFormat) -> String {
    Carve::new()
        .import_from(
            source,
            format,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn a_lazy_tag_line_continues_the_paragraph() {
    let cases = [
        ("> text\n<br>\nmore\n", "> text\n> `<br>`{=html}\n> more\n"),
        (
            "- text\n<img src=\"u\">\n",
            "- text\n  `<img src=\"u\">`{=html}\n",
        ),
        ("[^x]: text\n</b>\n", "[^x]: text\n  `</b>`{=html}\n"),
        (
            "[^x]: - text\n    <br>\nmore\n",
            "[^x]: - text\n        `<br>`{=html}\n        more\n",
        ),
        (
            "> # H\n<br>\nmore\n",
            "> = H\n\n```=html\n<br>\nmore\n```\n",
        ),
        (
            "> text\n<div>\nmore\n",
            "> text\n\n```=html\n<div>\nmore\n```\n",
        ),
        // Only the first of these tags is in a paragraph.
        (
            "> text\n<br>\n# H\n<br>\nz\n",
            "> text\n> `<br>`{=html}\n\n= H\n\n```=html\n<br>\nz\n```\n",
        ),
        ("> [a]: /u\n<br>\nx\n", "> `<br>`{=html}\n> x\n\n[a]: /u\n"),
    ];
    for (source, expected) in cases {
        assert_eq!(import(source, ImportFormat::Gfm), expected, "{source:?}");
        if !source.starts_with("[^") {
            assert_eq!(
                import(source, ImportFormat::Markdown),
                expected,
                "{source:?}"
            );
        }
    }
}

#[test]
fn a_run_of_lazy_tag_lines_stays_linear() {
    let source = format!("> text\n{}", "<br>\n".repeat(20_000));
    let written = import(&source, ImportFormat::Gfm);
    assert_eq!(written.matches("`<br>`{=html}").count(), 20_000);
}
