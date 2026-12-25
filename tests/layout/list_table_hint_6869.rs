//! A flattened table names the import option that keeps its blocks (carve-js 6869).

use carve::api::{self, ImportFormat, ImportOptions};

const HINT: &str = "The blocks in the cells of this table were flattened; the import option listTable (--list-table) keeps them";
const LIST: &str =
    "<table><tr><th>A</th></tr><tr><td><ul><li>x</li><li>y</li></ul></td></tr></table>";

fn hints_with(input: &str, from: ImportFormat, list_table: bool) -> Vec<String> {
    let mut options = ImportOptions::default();
    options.from = from;
    options.list_table = list_table;
    api::import_document(input, &options)
        .expect("import")
        .diagnostics
        .into_iter()
        .filter(|entry| entry.message == HINT)
        .filter_map(|entry| entry.path)
        .collect()
}

fn hints(html: &str) -> Vec<String> {
    hints_with(html, ImportFormat::Html, false)
}

#[test]
fn the_first_flattened_cell_says_it_and_the_record_stays() {
    let got = api::import_document(LIST, &ImportOptions::default()).expect("import");
    let cell = "/children/0/children/1/children/0/children/0";
    assert_eq!(got.source, "|= A |\n| x y |\n");
    let paths: Vec<_> = got
        .diagnostics
        .iter()
        .filter_map(|e| e.path.clone())
        .collect();
    let below = [
        "",
        "/children/0/children/0",
        "/children/0/children/0/children/0",
        "/children/0/children/1",
        "/children/0/children/1/children/0",
    ];
    assert_eq!(paths, below.map(|path| format!("{cell}{path}")));
    assert_eq!(hints(LIST), [cell]);
}

#[test]
fn a_table_with_two_flattened_cells_says_it_once() {
    for cell in [
        "<p>x</p><p>y</p>",
        "<pre><code>x</code></pre>",
        "<pre><code>x\ny</code></pre>",
        "<h2>x</h2>",
        "<blockquote><p>x</p></blockquote>",
        "<dl><dt>a</dt><dd>b</dd></dl>",
        "<table><tr><td><ul><li>n</li></ul></td></tr></table>",
    ] {
        let html = format!("<table><tr><td>{cell}</td><td>{cell}</td></tr></table>");
        assert_eq!(
            hints(&html),
            ["/children/0/children/0/children/0/children/0"],
            "{cell}"
        );
    }
}

#[test]
fn each_table_says_it() {
    assert_eq!(
        hints(&format!("{LIST}<blockquote>{LIST}</blockquote>")),
        [
            "/children/0/children/1/children/0/children/0",
            "/children/1/children/0/children/1/children/0/children/0"
        ]
    );
}

#[test]
fn a_nested_table_says_it_only_once_with_its_outer_table() {
    // The writer reports the scope of the outer cell, not the cell.
    let html = "<table><tr><th scope=rowgroup><table><tr><td><h2>a</h2></td></tr></table></th><td><h2>b</h2></td></tr></table>";
    assert_eq!(hints(html).len(), 1);
}

#[test]
fn a_paragraph_cell_does_not_say_it() {
    assert!(hints("<table><tr><td><p>x</p></td></tr></table>").is_empty());
    assert_eq!(
        hints("<table><tr><td><p>x</p></td><td><ul><li>y</li></ul></td></tr></table>"),
        ["/children/0/children/0/children/0/children/1"]
    );
}

#[test]
fn a_row_span_table_names_its_first_cell_and_a_caption_table_none() {
    assert_eq!(
        hints(
            "<table><tr><td><h2>a</h2></td><td rowspan=2><h2>b</h2></td></tr><tr><td><h2>c</h2></td></tr></table>"
        ),
        ["/children/0/children/0/children/0/children/0"]
    );
    assert!(
        hints(
            "<table><caption><table><tr><td><h2>a</h2></td></tr></table></caption><tr><td>b</td></tr></table>"
        )
        .is_empty()
    );
}

#[test]
fn the_option_or_a_format_without_it_silences_the_message() {
    assert!(hints_with(LIST, ImportFormat::Html, true).is_empty());
    assert!(hints_with(LIST, ImportFormat::Gfm, false).is_empty());
    let bbcode = "[table][tr][td][list][*]x[*]y[/list][/td][/tr][/table]";
    assert!(hints_with(bbcode, ImportFormat::Bbcode, false).is_empty());
}
