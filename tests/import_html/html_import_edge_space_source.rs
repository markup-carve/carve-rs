//! C2-M-081: whitespace trimmed at the edge of a block is reported at the HTML text node that held it, also when
//! the text came through an element the import unwraps. Expected ranges are carve-js output.
use carve::api::{self, ImportOptions};

#[test]
fn edge_whitespace_is_reported_at_its_text_node() {
    for (html, want) in [
        ("<a>a </a>", (3, 5)),
        ("<p><a>a </a></p>", (6, 8)),
        ("<p><a> a</a>b</p>", (6, 8)),
    ] {
        let imported = api::import_document(html, &ImportOptions::default()).expect("HTML import");
        let ranges: Vec<(usize, usize)> = imported
            .diagnostics
            .iter()
            .filter(|entry| entry.code == "import-whitespace-normalized")
            .filter_map(|entry| entry.range.as_ref())
            .map(|range| (range.start_offset, range.end_offset))
            .collect();
        assert_eq!(ranges, [want], "{html}");
    }
}
