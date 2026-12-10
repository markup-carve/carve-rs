//! C2-M-081: whitespace removed at a block edge or around a line ending is reported at the HTML text node that
//! held it, also when that text is only whitespace, sits in a math element read as text, or was held back as table text
//! (carve-rs#5743). Expected ranges are carve-js output.
use carve::api::{self, ImportOptions};

fn whitespace_ranges(html: &str) -> Vec<(usize, usize)> {
    let imported = api::import_document(html, &ImportOptions::default()).expect("HTML import");
    imported
        .diagnostics
        .iter()
        .filter(|entry| entry.code == "import-whitespace-normalized")
        .map(|entry| {
            assert_eq!(entry.foreign_type.as_deref(), Some("#text"), "{html}");
            let range = entry.range.as_ref().expect("source range");
            (range.start_offset, range.end_offset)
        })
        .collect()
}

#[test]
fn whitespace_only_text_is_named_at_its_text_node() {
    assert_eq!(whitespace_ranges("<a onclick=0>\n "), [(13, 15), (13, 15)]);
    assert_eq!(
        whitespace_ranges("</template><a onclick=1>\n<ul onclick=3></em>"),
        [(24, 25)]
    );
}

#[test]
fn mathml_text_is_named_at_its_text_node() {
    assert_eq!(
        whitespace_ranges("<!--c--><math onclick=1></div></caption>\n"),
        [(40, 41)]
    );
}

#[test]
fn held_table_text_is_located_where_it_was_written() {
    assert_eq!(
        whitespace_ranges("<!DOCTYPE html><html><body><table onclick=1/> a"),
        [(45, 47)]
    );
}

#[test]
fn a_line_ending_after_two_mathml_texts_is_reported_once() {
    assert_eq!(
        whitespace_ranges("<p><math><mi>a <a> \n\t"),
        [(18, 21), (18, 21)]
    );
    assert_eq!(
        whitespace_ranges("<table><math><mi>a <svg> \n "),
        [(24, 27), (24, 27)]
    );
}
