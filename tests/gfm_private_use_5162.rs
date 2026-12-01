//! carve-rs#5162: `CommonMark` numeric references preserve every Unicode scalar.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};
use std::collections::BTreeSet;

fn gfm(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

fn reference(point: u32, decimal: bool) -> String {
    if decimal {
        format!("&#{point};")
    } else {
        format!("&#x{point:X};")
    }
}

#[test]
fn five_contexts_for_one_hundred_valid_points() {
    let mut points = BTreeSet::new();
    for plane in 0..=16 {
        points.extend([plane * 0x10000 + 0xFFFE, plane * 0x10000 + 0xFFFF]);
    }
    points.extend(0xFDD0..=0xFDEF);
    points.extend([
        0xE000,
        0xE001,
        0xF8FE,
        0xF8FF,
        0xF0000,
        0xFFFFD,
        0x0010_0000,
        0x0010_FFFD,
    ]);
    for i in 1..=10 {
        points.insert(0xE001 + i * (0xF8FE - 0xE001) / 11);
    }
    for i in 1..=8 {
        points.insert(0xF0000 + i * (0xFFFFD - 0xF0000) / 9);
        points.insert(0x0010_0000 + i * (0x0010_FFFD - 0x0010_0000) / 9);
    }
    assert_eq!(points.len(), 100);

    let mut variants = 0;
    for point in points {
        let ch = char::from_u32(point).unwrap();
        for context in 0..5 {
            let entity = reference(point, context % 2 == 1);
            let (input, expected) = match context {
                0 => (entity, format!("{ch}\n")),
                1 => (
                    format!("before {entity} after"),
                    format!("before {ch} after\n"),
                ),
                2 => (format!("> {entity}"), format!("> {ch}\n")),
                3 => (format!("- {entity}"), format!("- {ch}\n")),
                _ => (
                    format!("[{entity}](https://example.test/)"),
                    format!("[{ch}](https://example.test/)\n"),
                ),
            };
            assert_eq!(gfm(&input), expected, "U+{point:04X} context {context}");
            variants += 1;
        }
    }
    assert_eq!(variants, 500);
}

#[test]
fn complete_private_use_and_noncharacter_ranges() {
    let points = (0xE000..=0xF8FF)
        .chain(0xF0000..=0xFFFFD)
        .chain(0x0010_0000..=0x0010_FFFD)
        .chain(0xFDD0..=0xFDEF)
        .chain((0..=16).flat_map(|plane| [plane * 0x10000 + 0xFFFE, plane * 0x10000 + 0xFFFF]));
    let mut batch = Vec::with_capacity(512);
    let mut checked = 0;
    for point in points {
        batch.push(point);
        if batch.len() == 512 {
            check_batch(&batch);
            checked += batch.len();
            batch.clear();
        }
    }
    if !batch.is_empty() {
        check_batch(&batch);
        checked += batch.len();
    }
    assert_eq!(checked, 137_534);
}

fn check_batch(points: &[u32]) {
    let input = points
        .iter()
        .map(|&point| reference(point, false))
        .collect::<Vec<_>>()
        .join(" ");
    let expected = points
        .iter()
        .map(|&point| char::from_u32(point).unwrap().to_string())
        .collect::<Vec<_>>()
        .join(" ")
        + "\n";
    assert_eq!(gfm(&input), expected, "batch starting U+{:04X}", points[0]);
}

#[test]
fn invalid_points_and_literal_contexts() {
    assert_eq!(gfm("&#0; &#xD800; &#xDFFF; &#x110000;"), "� � � �\n");
    assert_eq!(gfm("`&#xE000;`"), "`&#xE000;`\n");
    assert_eq!(
        gfm("<span>&#xE000;</span>"),
        "`<span>`{=html}`</span>`{=html}\n"
    );
    assert_eq!(
        gfm("[x](https://example.test/&#xE000; \"&#xE000;\")"),
        "[x](https://example.test/%EE%80%80 \"\")\n"
    );
    assert_eq!(gfm("&#xE000; #xE001;"), " \\#xE001;\n");
    assert_eq!(gfm("&#xE000; &#35;xE001;"), " \\#xE001;\n");
    assert_eq!(gfm("&#xE000; &num;xE001;"), " \\#xE001;\n");
    assert_eq!(gfm("&#xE000; &#35;x&#69;001;"), " \\#xE001;\n");
    assert_eq!(
        gfm("&#xE000; [x](https://a.test/&#37;EE%80%81)"),
        " [x](https://a.test/%EE%80%81)\n"
    );
    assert_eq!(gfm("&#xE000; &#xE001;"), " \n");
    assert_eq!(gfm("&#xE000; #xE001"), " \\#xE001\n");
    assert_eq!(gfm("&#xE000; #xE0017"), " \\#xE0017\n");
}

#[test]
fn numeric_links_follow_authored_url_spelling() {
    assert_eq!(
        gfm("[x](https://a.test/&#xE000; foo%20)"),
        "[x]([https://a.test/&\\#xE000](https://a.test/&#xE000); foo%20)\n"
    );
    assert_eq!(
        gfm("[x](https://a.test/&#xE000;%EE%80%81)"),
        "[x](https://a.test/%EE%80%81)\n"
    );
    assert_eq!(
        gfm("[x](https://a.test/&#xE000;&#37;20)"),
        "[x](https://a.test/%EE%80%80%20)\n"
    );
    assert_eq!(
        gfm("[x](https://a.test/&#xE000; \"%20\")"),
        "[x](https://a.test/%EE%80%80 \"%20\")\n"
    );
    assert_eq!(
        gfm("[x](https://a.test/&#xE000; \"title ](%20\")"),
        "[x](https://a.test/%EE%80%80 \"title ](%20\")\n"
    );
    assert_eq!(
        gfm("[x](https://a.test/&#xE000;%20](foo) \"title\")"),
        "[x](https://a.test/%20](foo) \"title\")\n"
    );
    assert_eq!(
        gfm("[x `[`](https://a.test/&#xE000;%20)"),
        "[x `[`](https://a.test/%20)\n"
    );
    assert_eq!(
        gfm("[x](<https://a.test/&#xE000;%20>)"),
        "[x](https://a.test/%20)\n"
    );
    assert_eq!(
        gfm("[x](https://a.test/&#xE000;\\&foo;)"),
        "[x](https://a.test/&foo;)\n"
    );
    assert_eq!(
        gfm("[x](https://a.test/&#xE000;\\&#xE001;)"),
        "[x](https://a.test/&#xE001;)\n"
    );
    assert_eq!(
        gfm("[x](https://a.test/&#xE000;\\&#xE000;)"),
        "[x](https://a.test/&#xE000;)\n"
    );
}

#[test]
fn angle_destinations_read_the_whole_authored_url() {
    assert_eq!(
        gfm("<https://a/&#xE000;%20>"),
        "[https://a/%20](https://a/%20)\n"
    );
    assert_eq!(
        gfm("[x](<https://a/\\>%20&#xE000;>)"),
        "[x](https://a/>%20)\n"
    );
}

#[test]
fn raw_html_reference_definitions_and_markdown_import() {
    assert_eq!(
        gfm("<span title=\"&#xE000;\">x</span>"),
        "`<span title=\"&#xE000;\">`{=html}x`</span>`{=html}\n"
    );
    assert_eq!(
        gfm("&#xE000; http://\u{7}foo"),
        " [http://\u{7}foo](http://%07foo)\n"
    );
    let reference = Carve::new()
        .import_from(
            "[x][ref]\n\n[ref]: https://example.test/&#xE000;",
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    assert_eq!(
        reference.source,
        "[x][ref]\n\n[ref]: https://example.test/\n"
    );
    assert_eq!(
        reference
            .diagnostics
            .iter()
            .filter(|entry| entry.channel == "render-loss")
            .count(),
        0
    );
    let markdown = Carve::new()
        .import_from(
            "&#xE000;",
            ImportFormat::Markdown,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source;
    assert_eq!(markdown, "\n");
}
