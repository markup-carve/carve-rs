//! Port of carve-js#5990: the Markdown writer reports list-table span marks
//! on their source list items (carve#7178).

use carve::api::{self, Carve, Error, ParseOptions, extensions};
use carve::export::{self, ExportOptions, Target};

const SOURCE: &str = "::: list-table\n- - a\n  - b\n- - ^\n  - <\n:::\n";

fn tree() -> api::Tree {
    let mut carve = Carve::new();
    carve
        .register(extensions::list_table(
            extensions::ListTableOptions::default(),
        ))
        .unwrap();
    carve.parse(SOURCE, &ParseOptions::default()).unwrap()
}

#[test]
fn reports_each_mark_on_its_source_item_without_changing_the_output() {
    let result = export::to_markdown(&tree(), &ExportOptions::default()).unwrap();
    assert_eq!(
        result.output,
        "|  |  |\n| --- | --- |\n| a | b |\n|  |  |\n"
    );
    let codes: Vec<_> = result.diagnostics.iter().map(|d| d.code.as_str()).collect();
    assert_eq!(
        codes,
        [
            "table-header-row-demoted",
            "table-span-flattened",
            "table-span-flattened"
        ]
    );
    let paths: Vec<_> = result.diagnostics[1..]
        .iter()
        .map(|d| d.path.as_deref())
        .collect();
    assert_eq!(
        paths,
        [
            Some("/children/0/slots/rows/0/children/1/children/0/children/0"),
            Some("/children/0/slots/rows/0/children/1/children/0/children/1")
        ]
    );
}

#[test]
fn strict_losses_counts_both_marks_past_the_record_cap() {
    let error = export::export_to(Target::Markdown, &tree(), &{
        let mut value = ExportOptions::default();
        value.strict_losses = true;
        value.max_losses = 1;
        value
    })
    .unwrap_err();
    let Error::Export {
        diagnostics,
        suppressed_diagnostics,
        ..
    } = error
    else {
        panic!("expected a capped export loss: {error:?}");
    };
    assert_eq!(diagnostics[0].code, "table-header-row-demoted");
    assert_eq!(suppressed_diagnostics, 2);
}

#[test]
fn native_span_anchor_still_reports_one_loss() {
    let tree = api::parse("| a | < |\n", &ParseOptions::default()).unwrap();
    let result = export::to_markdown(&tree, &ExportOptions::default()).unwrap();
    assert_eq!(result.diagnostics.len(), 1);
    assert_eq!(result.diagnostics[0].code, "table-span-flattened");
    assert_eq!(
        result.diagnostics[0].path.as_deref(),
        Some("/children/0/children/0/children/0/children/0")
    );
}
