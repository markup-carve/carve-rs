//! carve#8849: html5ever compares each attribute name with all names of its tag, and walks its open elements for each
//! block start tag. The HTML import keeps both short, so that its time grows with the size of the input.

use carve::api::{self, Imported};
use std::fmt::Write as _;

fn import(html: &str) -> Result<Imported, api::Error> {
    api::Carve::default().import_document(html, &api::ImportOptions::default())
}

fn assert_refused(html: &str) {
    let error = import(html).err().unwrap().to_string();
    assert!(
        error.contains("Foreign input exceeds the engine tree depth limit of 616"),
        "{error}"
    );
}

fn attributes(count: usize) -> String {
    (0..count).fold(String::new(), |mut all, at| {
        let _ = write!(all, " a{at}={at}");
        all
    })
}

/// Compared one by one, 100,000 names take minutes.
#[test]
fn many_attributes_on_one_tag_are_read() {
    let source = import(&format!("<div{}>x</div>", attributes(20_000)))
        .unwrap()
        .source;
    assert!(source.starts_with("{a0=0 a1=1 a2=2 ") && source.contains(" a19999=19999}"));
    let end_tag = format!("<p>x</p{}>", attributes(100_000));
    assert_eq!(import(&end_tag).unwrap().source, "x\n");
}

#[test]
fn the_first_attribute_of_a_name_counts() {
    let many = attributes(150);
    let source = |html: &str| import(html).unwrap().source;
    assert_eq!(
        source(&format!("<div{many} A3=x a149=x B='<p>' b=z>t</div>")),
        source(&format!("<div{many} b='<p>'>t</div>"))
    );
    // The same text elsewhere is no tag.
    let comment = import(&format!("<p>a<!-- <b{many}> -->c</p>")).unwrap();
    assert!(!comment.source.contains("a149"), "{}", comment.source);
    let code = source(&format!("<p title=\"<b{many}>\">&<i{many}>c</i></p>"));
    assert_eq!(code.matches("a149").count(), 2, "{code}");
}

/// The tag, what follows it and its end keep their place in the source.
#[test]
fn a_wide_tag_keeps_its_range() {
    let html = format!("<p>&<img src=g.png{} onclick=x>y</p>", attributes(150));
    let (start, end) = (4, html.find(">y").unwrap() + 1);
    let imported = import(&html).unwrap();
    let range = imported
        .diagnostics
        .iter()
        .find(|entry| entry.message.contains("onclick"))
        .and_then(|entry| entry.range)
        .unwrap();
    assert_eq!((range.start_offset, range.end_offset), (start, end));
}

/// An error in a tag ends the text in front of it, also when the tag is read in parts.
#[test]
fn a_wide_tag_keeps_its_errors() {
    let ranges = |attributes: &str| {
        let html = format!("<p>k</p><table>  abc  <p{attributes}>x</table>");
        let imported = import(&html).unwrap();
        let ranges = imported.diagnostics.iter().filter_map(|entry| entry.range);
        ranges
            .map(|range| (range.start_offset, range.end_offset))
            .collect::<Vec<_>>()
    };
    let many = attributes(150);
    assert_eq!(
        ranges(&format!("{many} a0=1")),
        ranges(&format!(" a0=1{many}"))
    );
    assert_ne!(
        ranges(&format!("{many} b0=1")),
        ranges(&format!("{many} a0=1"))
    );
    let cut_at = |gap: &str| ranges(&many.replace(" a64=", &format!("{gap}a64=")));
    assert_eq!(cut_at(" / "), ranges(&many.replace(" a63=", " / a63=")));
    assert_ne!(cut_at(" / "), cut_at("   "));
    // Text that is not a token yet when the tag starts ends in front of it.
    let before = |start: &str, tag: &str| {
        let html = format!("<table>{start}{tag}>y</table>");
        let end = html.find("<p").unwrap();
        let imported = import(&html).unwrap();
        let ranges = imported.diagnostics.iter().filter_map(|entry| entry.range);
        ranges
            .filter(|range| range.start_offset < end)
            .map(|range| (range.start_offset, range.end_offset))
            .collect::<Vec<_>>()
    };
    for start in ["  abc  &amp", "  abc  &", "<meta charset=utf-8>  abc  "] {
        let wide = before(start, &format!("<p{many}"));
        assert!(!wide.is_empty(), "{start}");
        assert_eq!(wide, before(start, "<p"), "{start}");
    }
    // An attribute whose name starts with U+FEFF is not one without it.
    let source = |name: &str| {
        let html = format!("<p{} {name}=1 q=2>x</p>", attributes(64));
        import(&html).unwrap().source
    };
    assert!(source("z").contains(" z=1"));
    assert!(!source("\u{feff}z").contains("z=1"));
}

/// Parsed in full, the deep ones take about a minute.
#[test]
fn a_late_frameset_drops_a_deep_body() {
    let deep = "<div>".repeat(10_000);
    for html in [
        format!("<!DOCTYPE html>{deep}<frameset>"),
        format!("<!DOCTYPE html>{deep}</section></p><b></b><FRAMESET>"),
        format!("<!DOCTYPE html>{deep}</body> <div><!-- a --><frameset>"),
        format!("<!DOCTYPE html>{deep}<!-- <frameset> --><frameset><svg>"),
        // With SVG, MathML or a template in front of the frameset all tags are read.
        format!(
            "<!DOCTYPE html>{}<svg></svg><frameset>",
            "<div>".repeat(700)
        ),
        format!(
            "<!DOCTYPE html>{}<x><svg></x><frameset>",
            "<div>".repeat(700)
        ),
    ] {
        let imported = import(&html).unwrap();
        assert_eq!(imported.source, "\n");
        let codes: Vec<_> = imported
            .diagnostics
            .iter()
            .map(|entry| entry.code.as_str())
            .collect();
        assert_eq!(codes, ["import-element-dropped", "import-element-mapped"]);
    }
    // `<html>` does not lead back into the body, so the comment does not go there.
    let html = format!(
        "<!DOCTYPE html>{}</body><html><div><!-- a --><frameset>",
        "<div>".repeat(700)
    );
    assert_eq!(import(&html).unwrap().diagnostics.len(), 2);
    for html in [
        format!("<!DOCTYPE html>{deep}<!-- <frameset> -->"),
        format!("<!DOCTYPE html>{deep}<img><frameset>"),
        format!("<!DOCTYPE html>{deep}x<frameset>"),
        format!("<!DOCTYPE html>{deep}<textarea><frameset>"),
        format!("<!DOCTYPE html>{}<svg><frameset>", "<div>".repeat(700)),
    ] {
        assert_refused(&html);
    }
}

#[test]
fn blocks_between_runs_in_bold_are_refused() {
    let run = format!("{}<div>", "<span>".repeat(20));
    // Parsed in full, this takes minutes.
    assert_refused(&format!("<b>{}", run.repeat(5_000)));
    // One `</b>` moves at most eight of the blocks.
    let runs = |count| format!("<b>{}x</b>", run.repeat(count));
    assert_refused(&runs(5_000));
    assert_refused(&runs(37));
    let error = import(&runs(36)).err().unwrap().to_string();
    assert!(error.contains("nesting limit of 200 levels"), "{error}");
}

/// Each `<div>` goes in front of its table. The search for that place started at the first child of the body.
#[test]
fn many_tables_with_a_block_are_imported() {
    let source = import(&"<table><div>x".repeat(300)).unwrap().source;
    assert_eq!(source.matches('x').count(), 300);
}
