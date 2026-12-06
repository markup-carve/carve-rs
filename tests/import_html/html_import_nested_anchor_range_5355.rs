use carve::api::{self, ImportOptions};

#[test]
fn a_nested_anchor_start_ends_the_earlier_anchor_source_range() {
    for (html, source) in [
        (
            "<p><a href=\"/u\" onclick=\"x\">a<a href=\"/v\">b</a></a></p>",
            "[a](/u)[b](/v)\n",
        ),
        (
            "<div><p><a href=\"/u\" onclick=\"x\"><em>a<a href=\"/v\">b</a></em></a></p></div>",
            ":::\n[/a/](/u)/[b](/v)/\n:::\n",
        ),
    ] {
        let starts: Vec<_> = html.match_indices("<a ").map(|(at, _)| at).collect();
        let imported = api::import_document(html, &ImportOptions::default()).expect("HTML import");
        assert_eq!(imported.source, source);
        let dropped = imported
            .diagnostics
            .iter()
            .find(|entry| entry.code == "import-attribute-dropped")
            .expect("dropped onclick");
        let range = dropped.range.as_ref().expect("source range");
        assert_eq!(
            (range.start_offset, range.end_offset),
            (starts[0], starts[1])
        );
    }
}

#[test]
fn sequential_anchors_keep_their_explicit_end_tags() {
    let html = "<p><a href=\"/u\" onclick=\"x\">a</a><a href=\"/v\">b</a></p>";
    let imported = api::import_document(html, &ImportOptions::default()).expect("HTML import");
    let dropped = imported
        .diagnostics
        .iter()
        .find(|entry| entry.code == "import-attribute-dropped")
        .expect("dropped onclick");
    let range = dropped.range.as_ref().expect("source range");
    assert_eq!(range.end_offset, html.find("</a>").unwrap() + 4);
}

#[test]
fn svg_anchor_does_not_close_an_html_anchor() {
    let html = "<p><a href='/u' onclick='x'>before<svg><a>inside</a></svg>after</a></p>";
    let imported = api::import_document(html, &ImportOptions::default()).expect("HTML import");
    let dropped = imported
        .diagnostics
        .iter()
        .find(|entry| entry.code == "import-attribute-dropped")
        .expect("dropped onclick");
    let range = dropped.range.as_ref().expect("source range");
    assert_eq!(range.end_offset, html.rfind("</a>").unwrap() + 4);
}

#[test]
fn anchor_inside_object_keeps_the_outer_anchor_open() {
    let html =
        "<p><a href='/u' onclick='x'>before<object><a href='/v'>inside</a></object>after</a></p>";
    let imported = api::import_document(html, &ImportOptions::default()).expect("HTML import");
    let dropped = imported
        .diagnostics
        .iter()
        .find(|entry| entry.code == "import-attribute-dropped")
        .expect("dropped onclick");
    let range = dropped.range.as_ref().expect("source range");
    assert_eq!(range.end_offset, html.rfind("</a>").unwrap() + 4);
}

#[test]
fn anchor_inside_template_keeps_the_outer_anchor_open() {
    let html = "<p><a href='/u' onclick='x'>before<template><a href='/v'>inside</a></template>after</a></p>";
    let imported = api::import_document(html, &ImportOptions::default()).expect("HTML import");
    let dropped = imported
        .diagnostics
        .iter()
        .find(|entry| entry.code == "import-attribute-dropped")
        .expect("dropped onclick");
    let range = dropped.range.as_ref().expect("source range");
    assert_eq!(range.end_offset, html.rfind("</a>").unwrap() + 4);
}

#[test]
fn anchor_inside_table_cell_keeps_the_outer_anchor_open() {
    let html = "<p><a href='/u' onclick='x'>before<table><tr><td><a href='/v'>inside</a></td></tr></table>after</a></p>";
    let imported = api::import_document(html, &ImportOptions::default()).expect("HTML import");
    let dropped = imported
        .diagnostics
        .iter()
        .find(|entry| entry.code == "import-attribute-dropped")
        .expect("dropped onclick");
    let range = dropped.range.as_ref().expect("source range");
    assert_eq!(range.end_offset, html.rfind("</a>").unwrap() + 4);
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
    let imported = api::import_document(html, &ImportOptions::default()).expect("HTML import");
    let dropped = imported
        .diagnostics
        .iter()
        .find(|entry| entry.code == "import-attribute-dropped")
        .expect("dropped onclick");
    let range = dropped.range.as_ref().expect("source range");
    assert_eq!(range.end_offset, html.rfind("</a>").unwrap() + 4);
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

#[test]
fn processed_template_end_with_nested_anchor_keeps_its_range() {
    let html = "<template onclick=x><a href=/u><select><option>x</template>";
    let imported = api::import_document(html, &ImportOptions::default()).expect("HTML import");
    let dropped = imported
        .diagnostics
        .iter()
        .find(|entry| entry.code == "import-element-dropped")
        .expect("dropped template");
    let range = dropped.range.as_ref().expect("source range");
    assert_eq!(range.end_offset, html.len());
}

#[test]
fn implicitly_closed_cell_does_not_mask_later_anchor_close() {
    let html = "<a onclick=x href=/u>before<table><tr><td>cell</table>after<a href=/v>new</a>";
    let imported = api::import_document(html, &ImportOptions::default()).expect("HTML import");
    let dropped = imported
        .diagnostics
        .iter()
        .find(|entry| entry.code == "import-attribute-dropped")
        .expect("dropped onclick");
    let range = dropped.range.as_ref().expect("source range");
    assert_eq!(range.end_offset, html.find("<a href=/v>").unwrap());
}
