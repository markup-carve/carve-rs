//! The HTML tokenizer stops behind a script and behind a `meta` that names an encoding; the import reads on (carve-rs#6365).

use carve::api::{Carve, ImportFormat, ImportOptions, Imported};

const BOM: char = '\u{feff}';

const STOPS: [&str; 6] = [
    "<meta charset=utf-8>",
    "<meta http-equiv=content-type content=\"text/html; charset=utf-8\">",
    "<script>x</script>",
    "<meta charset=utf-8><meta charset=utf-8>",
    "<script>x</script><meta charset=utf-8>",
    "<meta charset=utf-8><script>x</script><meta charset=utf-8>",
];

fn import(source: &str, format: ImportFormat) -> Imported {
    Carve::new()
        .import_document(source, &ImportOptions::new(format))
        .unwrap()
}

#[test]
fn raw_html_keeps_the_ids_around_a_stop() {
    for stop in STOPS {
        for raw in [
            format!("<div>{stop}<p id=FOO>s</p></div>"),
            format!("<div><p>a</p>{stop}<p id=FOO>s</p></div>"),
            format!("<div><p id=FOO>s</p>{stop}</div>"),
            format!("<div>{stop}<p>a</p>{stop}<p id=FOO>s</p></div>"),
        ] {
            for (format, source) in [
                (ImportFormat::Gfm, format!("[x](#FOO)\n\n# Foo\n\n{raw}\n")),
                (
                    ImportFormat::Markdown,
                    format!("{raw}\n\n# Foo\n\n[x](#FOO)\n"),
                ),
                (
                    ImportFormat::Djot,
                    format!("[x](#FOO)\n\n# Foo\n\n```=html\n{raw}\n```\n"),
                ),
            ] {
                let imported = import(&source, format);
                assert!(imported.source.contains("[x](#FOO)"), "{source}");
                assert!(
                    imported
                        .diagnostics
                        .iter()
                        .all(|entry| entry.code != "link-fragment-case-rewritten"),
                    "{source}"
                );
            }
        }
    }
}

#[test]
fn an_html_import_keeps_the_text_around_a_stop() {
    for stop in STOPS {
        for (html, source) in [
            (format!("{stop}tail"), "tail\n"),
            (format!("<p>a</p>{stop}tail"), "a\n\ntail\n"),
            (format!("<p>a</p>{stop}"), "a\n"),
            (
                format!("{stop}one<p>a</p>{stop}two<p>b</p>{stop}three"),
                "one\n\na\n\ntwo\n\nb\n\nthree\n",
            ),
            (
                format!("<!doctype html><html><head>{stop}</head><body><p>a</p></body></html>"),
                "a\n",
            ),
        ] {
            assert_eq!(import(&html, ImportFormat::Html).source, source, "{html}");
        }
    }
}

#[test]
fn a_range_behind_a_stop_is_the_one_of_its_element() {
    for stop in STOPS {
        let html = format!("{stop}one <b onclick=z>two</b> three");
        let at = html.find("<b").unwrap();
        let imported = import(&html, ImportFormat::Html);
        assert!(
            imported.diagnostics.iter().any(|entry| {
                entry.code == "import-attribute-dropped"
                    && entry
                        .range
                        .as_ref()
                        .is_some_and(|range| range.start_offset == at)
            }),
            "{html}: {:?}",
            imported.diagnostics
        );
    }
}

#[test]
fn a_byte_order_mark_is_text() {
    for stop in STOPS {
        let html = format!("{BOM}<p>a{stop}{BOM}b</p>{stop}{BOM}c");
        assert_eq!(
            import(&html, ImportFormat::Html).source,
            format!("\n{BOM}\n\na{BOM}b\n\n{BOM}c\n"),
            "{html}"
        );
    }
    let imported = import(&format!("{BOM}x\n"), ImportFormat::Html);
    assert_eq!(imported.source, format!("\n{BOM}x\n"));
}

#[test]
fn a_range_behind_a_first_character_of_many_bytes_starts_at_the_tag() {
    for first in ["", "x", "\u{e9}", "\u{feff}", "\u{1f600}"] {
        for (tag, code) in [
            ("<input title=\"x<y\">", "import-element-dropped"),
            ("<b onclick=\"x<y\">z</b>", "import-attribute-dropped"),
        ] {
            let html = format!("{first}{tag}");
            let imported = import(&html, ImportFormat::Html);
            let starts: Vec<_> = imported
                .diagnostics
                .iter()
                .filter(|entry| entry.code == code)
                .map(|entry| entry.range.as_ref().unwrap().start_offset)
                .collect();
            assert_eq!(starts, [first.len()], "{html}");
        }
    }
}

#[test]
fn deep_raw_html_keeps_the_ids_behind_a_stop() {
    for stop in STOPS {
        let open = format!("<div>{stop}").repeat(300);
        let source = format!("[x](#FOO)\n\n# Foo\n\n{open}<p id=FOO>s</p>\n");
        let imported = import(&source, ImportFormat::Gfm);
        assert!(imported.source.contains("[x](#FOO)"), "{stop}");
    }
}

#[test]
fn a_tag_with_many_attributes_behind_a_stop_keeps_its_id() {
    // Read as one tag, the attributes behind the mark take quadratic time.
    let attributes: Vec<_> = (0..5_000).map(|n| format!("a{n}=1")).collect();
    let attributes = attributes.join(" ");
    for stop in STOPS {
        for mark in ["", "\u{feff}"] {
            let source = format!(
                "[x](#FOO)\n\n# Foo\n\n<div>{stop}{mark}<p {attributes} id=FOO>s</p></div>\n"
            );
            let imported = import(&source, ImportFormat::Gfm);
            assert!(imported.source.contains("[x](#FOO)"), "{stop}");
        }
    }
}
