use carve::api::{self, ImportOptions};

#[test]
fn anchor_inside_table_cell_keeps_the_outer_anchor_open() {
    // carve#7683: the anchor ends at the table; its copy after the table takes the `</a>`.
    let html = "<p><a href='/u' onclick='x'>before<table><tr><td><a href='/v'>inside</a></td></tr></table>after</a></p>";
    let end = html.rfind("</a>").unwrap() + 4;
    assert_eq!(
        dropped_ranges(html),
        [(3, html.find("<table>").unwrap()), (3, end)]
    );
}

fn dropped_ranges(html: &str) -> Vec<(usize, usize)> {
    let imported = api::import_document(html, &ImportOptions::default()).expect("HTML import");
    imported
        .diagnostics
        .iter()
        .filter(|entry| entry.code == "import-attribute-dropped")
        .map(|entry| {
            let range = entry.range.as_ref().expect("source range");
            (range.start_offset, range.end_offset)
        })
        .collect()
}

#[test]
fn a_closed_marker_does_not_link_a_later_unrelated_anchor() {
    let html = "<marquee><a onclick=x href=/u>inside</marquee><a href=/v>outside</a>";
    let imported = api::import_document(html, &ImportOptions::default()).expect("HTML import");
    let dropped = imported
        .diagnostics
        .iter()
        .find(|entry| entry.code == "import-attribute-dropped")
        .expect("dropped onclick");
    let range = dropped.range.as_ref().expect("source range");
    assert!(range.end_offset < html.find("<a href=/v>").unwrap());
}

#[test]
fn ignored_marker_end_does_not_end_the_anchor() {
    for html in [
        "<marquee><a onclick=x href=/u>before<template></marquee></template>after</a>",
        "<marquee><a onclick=x href=/u>before<select><option>x</marquee></select>after</a></marquee>",
    ] {
        let imported = api::import_document(html, &ImportOptions::default()).expect("HTML import");
        let dropped = imported
            .diagnostics
            .iter()
            .find(|entry| entry.code == "import-attribute-dropped")
            .expect("dropped onclick");
        let range = dropped.range.as_ref().expect("source range");
        assert_eq!(range.end_offset, html.find("</a>").unwrap() + 4);
    }
}

#[test]
fn implicitly_closed_cell_does_not_link_a_later_unrelated_anchor() {
    let html = "<table><tr><td><a onclick=x href=/u>one</table><a href=/v>two</a>";
    let imported = api::import_document(html, &ImportOptions::default()).expect("HTML import");
    let dropped = imported
        .diagnostics
        .iter()
        .find(|entry| entry.code == "import-attribute-dropped")
        .expect("dropped onclick");
    let range = dropped.range.as_ref().expect("source range");
    assert!(range.end_offset < html.find("<a href=/v>").unwrap());
}

#[test]
fn ignored_cell_end_inside_template_keeps_outer_anchor_open() {
    let html = "<p><a href=/u onclick=x>before<table><tr><td><template></td></template><a href=/v>inside</a></td></tr></table>after</a></p>";
    let end = html.rfind("</a>").unwrap() + 4;
    assert_eq!(
        dropped_ranges(html),
        [(3, html.find("<table>").unwrap()), (3, end)]
    );
}

#[test]
fn processed_marker_end_tags_keep_their_source_range_without_an_anchor() {
    for (html, marker, code) in [
        (
            "<template onclick=x><select><option>x</template>",
            "template",
            "import-element-dropped",
        ),
        (
            "<table><tr><td onclick=x><select><option>x</td></tr></table>",
            "td",
            "import-attribute-dropped",
        ),
    ] {
        let imported = api::import_document(html, &ImportOptions::default()).expect("HTML import");
        let dropped = imported
            .diagnostics
            .iter()
            .find(|entry| entry.code == code)
            .expect("dropped node or attribute");
        let range = dropped.range.as_ref().expect("source range");
        assert_eq!(
            range.end_offset,
            html.find(&format!("</{marker}>")).unwrap() + marker.len() + 3
        );
    }
}
