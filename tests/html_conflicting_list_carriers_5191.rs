use carve::api::{self, ImportOptions};

#[test]
fn contradictory_list_carriers_report_once() {
    for (tag, expected) in [("ul", "- > a\n- > b\n"), ("ol", ". > a\n. > b\n")] {
        let html = format!(
            "<{tag} data-carve-tight data-carve-loose><li><blockquote><p>a</p></blockquote></li><li><blockquote><p>b</p></blockquote></li></{tag}>"
        );
        let got = api::import_document(&html, &ImportOptions::default()).unwrap();
        assert_eq!(got.source, expected, "{html}");
        assert_eq!(got.diagnostics.len(), 1, "{html}: {:?}", got.diagnostics);
        let row = &got.diagnostics[0];
        assert_eq!(row.code, "import-carrier-ignored");
        assert_eq!(row.range.map(|r| r.start_offset), Some(0));
    }
}
