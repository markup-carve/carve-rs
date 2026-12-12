//! C2-M-081: an element ends where the HTML parser pops it, at the end of its own end tag or at the start of the
//! token that closed it (carve-rs#5523). An implied clone starts at its triggering token (carve-php#7119).
use carve::api::{self, ImportOptions};

fn dropped_ranges(html: &str) -> Vec<(usize, usize)> {
    let imported = api::import_document(html, &ImportOptions::default()).expect("HTML import");
    let mut ranges: Vec<(usize, usize)> = imported
        .diagnostics
        .iter()
        .filter(|entry| entry.code == "import-attribute-dropped")
        .map(|entry| {
            let range = entry.range.as_ref().expect("source range");
            (range.start_offset, range.end_offset)
        })
        .collect();
    ranges.sort_unstable();
    ranges
}

#[test]
fn a_later_end_tag_of_the_same_name_does_not_end_a_closed_element() {
    assert_eq!(
        dropped_ranges("<div><span onclick=x>a</div></span>z"),
        [(5, 22)]
    );
}

#[test]
fn a_foster_parented_sibling_does_not_end_the_row() {
    assert_eq!(
        dropped_ranges("<table><tr onclick=x><em>a</em></table>"),
        [(7, 31)]
    );
}

#[test]
fn foster_parented_text_does_not_hide_the_inserted_html_start() {
    assert_eq!(
        dropped_ranges("<!doctype html><table><tr><td>x</td></tr>y</table><html id=x>"),
        [(15, 61)]
    );
}

#[test]
fn foster_parented_inserted_html_keeps_source_order_in_a_thousand_variants() {
    let cells = [
        "<td>x</td>",
        "<td><b>x</b></td>",
        "<td>xy</td>",
        "<td><i>x</i></td>",
    ];
    let trailers = ["y", "zz", "é", "a b", "text"];
    for index in 0..1000 {
        let prefix = " ".repeat(index % 5);
        let trailer = format!("{}{}", trailers[index / 4 % 5], index);
        let table = format!("<table><tr>{}</tr>{}</table>", cells[index % 4], trailer);
        let input = format!("<!doctype html>{prefix}{table}<html id=x>");
        let start = input.find("<table>").unwrap();
        assert_eq!(
            dropped_ranges(&input),
            [(start, input.len())],
            "variant {index}"
        );
    }
}

#[test]
fn an_ignored_end_tag_does_not_end_the_header_cell() {
    assert_eq!(
        dropped_ranges("<table><tr><td><th onclick=x></td></tr></table>"),
        [(15, 34)]
    );
}

#[test]
fn a_nobr_start_tag_ends_the_open_nobr() {
    assert_eq!(
        dropped_ranges("<nobr onclick=x><nobr>a</nobr>b</nobr>"),
        [(0, 16)]
    );
}

#[test]
fn siblings_of_the_reproductions() {
    for (html, want) in [
        (
            "<table><form onclick=x><tr><td>a</td></tr></table>",
            vec![(7, 7)],
        ),
        (
            "<b><em><font onclick=x><h1>a</em>b",
            vec![(7, 23), (23, 34)],
        ),
        ("<b><h1><button onclick=x>x</b>y", vec![(7, 31)]),
        ("<td><a><nobr onclick=x></a></br>z", vec![(7, 23), (7, 33)]),
        ("<p onclick=x>a</span><div>b</div>", vec![(0, 21)]),
        ("<ul><li onclick=x>a</ul>b", vec![(4, 19)]),
        (
            "<table><tr><td><b onclick=x>a</td><td>c</td></tr></table>",
            vec![(15, 29)],
        ),
        ("<html><body onclick=x>a</body></body>", vec![(6, 37)]),
        ("<li><nobr onclick=x><li><nobr>", vec![(4, 20), (4, 24)]),
        (
            "<html onclick=x><frameset></html><frame></frameset>",
            vec![(0, 51)],
        ),
        (
            "<table>\n<a onclick=3><a onclick=4></tbody><a onclick=6>",
            vec![(8, 21), (21, 42), (42, 55)],
        ),
    ] {
        assert_eq!(dropped_ranges(html), want, "{html}");
    }
}
