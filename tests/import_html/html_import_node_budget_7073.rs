//! Port of the 0.1 HTML import span and node budget assertions:
//! carve-js 0.1.17 `test/html-import.test.ts` and
//! carve-php 0.1.18 `tests/HtmlImportSpanBoundTest.php`.

use carve::api::{self, Error, ImportLimitOption, ImportOptions};
use serde_json::{Value, json};

trait BoundedImport {
    fn bounded_import(
        &self,
        html: &str,
        options: &ImportOptions,
        max_nodes: usize,
    ) -> Result<api::Imported, Error>;
}

impl BoundedImport for api::Carve {
    fn bounded_import(
        &self,
        html: &str,
        options: &ImportOptions,
        max_nodes: usize,
    ) -> Result<api::Imported, Error> {
        let mut options = options.clone();
        options.max_nodes = Some(max_nodes);
        self.import_document(html, &options)
    }
}

fn import(html: &str, max_nodes: usize) -> Result<api::Imported, Error> {
    api::Carve::default().bounded_import(html, &ImportOptions::default(), max_nodes)
}

#[test]
fn html_node_budget_refuses_without_a_partial_tree() {
    assert!(matches!(
        import("<p>x</p>", 1).unwrap_err(),
        Error::ImportLimit {
            option: ImportLimitOption::MaxNodes,
            ..
        }
    ));
    let result = import("<p>x</p>", 2).unwrap();
    assert_eq!(result.source, "x\n");
    let call = json!({"call":"importDocument", "from":"html", "source":"<p>x</p>",
        "options":{"maxNodes":1}});
    let answer: Value = serde_json::from_str(&api::json::call(&call.to_string())).unwrap();
    assert_eq!(answer["error"]["name"], "ImportLimitError");
    assert_eq!(
        answer["error"]["message"],
        "HTML import nodes limit exceeded"
    );
}

#[test]
fn node_budget_is_html_only() {
    let call = json!({"call":"importDocument", "from":"gfm", "source":"x",
        "options":{"maxNodes":1}});
    let answer: Value = serde_json::from_str(&api::json::call(&call.to_string())).unwrap();
    assert_eq!(answer["error"]["name"], "CarveOptionError");
    assert_eq!(answer["error"]["message"], "option maxNodes: HTML only");
}

#[test]
fn huge_colspan_is_clamped_before_table_allocation() {
    for columns in [1_000, 1_001, 1_000_000_000] {
        let html = format!("<table><tr><td colspan=\"{columns}\">x</td></tr></table>");
        let result = api::import_document(&html, &ImportOptions::default()).unwrap();
        let tree: Value = serde_json::from_str(&api::encode_tree(&result.tree)).unwrap();
        assert_eq!(
            tree["children"][0]["columns"].as_array().unwrap().len(),
            1_000
        );
        assert_eq!(result.source.bytes().filter(|&b| b == b'|').count(), 1_001);
        assert!(
            result.diagnostics.is_empty(),
            "{columns}: {:?}",
            result.diagnostics
        );
    }
}

#[test]
fn mixed_spans_charge_all_covered_slots_in_both_table_paths() {
    let html = "<table><tr><td rowspan=\"3\" colspan=\"3\"><p>x</p><p>y</p></td></tr><tr></tr><tr></tr></table>";
    for list_table in [false, true] {
        let options = {
            let mut value = ImportOptions::default();
            value.list_table = list_table;
            value
        };
        let got = api::Carve::default().bounded_import(html, &options, 17);
        assert!(matches!(
            got.unwrap_err(),
            Error::ImportLimit {
                option: ImportLimitOption::MaxNodes,
                ..
            }
        ));
    }
}

#[test]
fn rowspan_is_bounded_by_its_group_before_slot_expansion() {
    let html = "<table><tr><td rowspan=\"1000000000\">x</td></tr><tr><td>y</td></tr></table>";
    let result = api::import_document(html, &ImportOptions::default()).unwrap();
    let tree: Value = serde_json::from_str(&api::encode_tree(&result.tree)).unwrap();
    assert_eq!(tree["children"][0]["columns"].as_array().unwrap().len(), 2);
    assert_eq!(
        tree["children"][0]["children"][0]["children"][0]["children"][0]["rowspan"],
        2
    );
}

#[test]
fn budget_counts_parsed_header_row_spans_before_head_split() {
    let html = "<table><tr><th rowspan=\"2\">x</th></tr><tr><td>y</td></tr></table>";
    let host = api::Carve::default();
    let options = ImportOptions::default();
    // The HTML parser inserts a tbody. Its eight parsed nodes plus the one
    // extra slot of the authored rowspan are charged before table reshaping.
    assert!(matches!(
        host.bounded_import(html, &options, 8).unwrap_err(),
        Error::ImportLimit {
            option: ImportLimitOption::MaxNodes,
            ..
        }
    ));
    assert!(host.bounded_import(html, &options, 9).is_ok());
}

#[test]
fn five_hundred_span_budget_variants_keep_the_same_tree() {
    for case in 0..500 {
        let columns = case % 6 + 1;
        let rows = case / 6 % 4 + 1;
        let list_table = case % 3 == 0;
        let before = if case % 2 == 0 { "<p>before</p>" } else { "" };
        let after = if case % 5 == 0 { "<p>after</p>" } else { "" };
        let cell = if list_table { "<p>x</p><p>y</p>" } else { "x" };
        let table_rows = "<tr></tr>".repeat(rows - 1);
        let html = format!(
            "{before}<table><tr><td colspan=\"{columns}\" rowspan=\"{rows}\">{cell}</td></tr>{table_rows}</table>{after}"
        );
        let opts = {
            let mut value = ImportOptions::default();
            value.list_table = list_table;
            value
        };
        let unbounded = api::import_document(&html, &opts).unwrap();
        let host = api::Carve::default();
        let bounded = host.bounded_import(&html, &opts, 10_000).unwrap();
        assert_eq!(bounded.source, unbounded.source, "case {case}");
        assert_eq!(
            api::encode_tree(&bounded.tree),
            api::encode_tree(&unbounded.tree),
            "case {case}"
        );
        let mut low = 0;
        let mut high = 10_000;
        while low < high {
            let mid = low + (high - low) / 2;
            if host.bounded_import(&html, &opts, mid).is_ok() {
                high = mid;
            } else {
                low = mid + 1;
            }
        }
        assert!(low > 0);
        assert!(
            matches!(
                host.bounded_import(&html, &opts, low - 1).unwrap_err(),
                Error::ImportLimit {
                    option: ImportLimitOption::MaxNodes,
                    ..
                }
            ),
            "case {case}"
        );
        assert!(
            host.bounded_import(&html, &opts, low).is_ok(),
            "case {case}"
        );
    }
}
