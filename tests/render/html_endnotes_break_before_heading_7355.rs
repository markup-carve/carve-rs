//! carve#7355: only the bare rule directly before the endnotes list is the
//! renderer's separator (C2-H-089); any other break is content (C2-M-029).

use carve::api::{self, ImportOptions};

const REFERENCE: &str = "<p>Ref<a role=\"doc-noteref\" href=\"#fn1\">1</a></p>";
const LIST: &str = "<ol><li id=\"fn1\"><p>Note</p></li></ol>";

fn imported(body: &str) -> (String, Vec<String>) {
    let html = format!("{REFERENCE}<section role=\"doc-endnotes\">{body}</section>");
    let got = api::import_document(&html, &ImportOptions::default()).expect("import");
    let codes = got.diagnostics.iter().map(|d| d.code.to_string()).collect();
    (got.source, codes)
}

fn expect(body: &str, source: &str) {
    assert_eq!(imported(body), (source.to_string(), vec![]), "{body}");
}

#[test]
fn keeps_a_thematic_break_separated_from_the_list_by_a_heading() {
    expect(
        &format!("<hr><h2>Notes</h2>{LIST}"),
        "Ref[^1]\n\n***\n\n[^1]: Note\n",
    );
}

#[test]
fn keeps_a_break_after_ordinary_content_and_before_the_discarded_heading() {
    expect(
        &format!("<p>Intro</p><hr>\n<h3>Notes</h3>\n{LIST}"),
        "Ref[^1]\n\nIntro\n\n***\n\n[^1]: Note\n",
    );
}

#[test]
fn drops_only_the_generated_break_next_to_the_list() {
    expect(
        &format!("<hr><h2>Notes</h2><hr>{LIST}"),
        "Ref[^1]\n\n***\n\n[^1]: Note\n",
    );
    expect(
        &format!("<h2>Notes</h2><hr>{LIST}"),
        "Ref[^1]\n\n[^1]: Note\n",
    );
}

#[test]
fn keeps_an_attributed_break_next_to_the_list() {
    expect(
        &format!("<h2>Notes</h2><hr class=\"rule\">{LIST}"),
        "Ref[^1]\n\n{.rule}\n***\n\n[^1]: Note\n",
    );
}
