//! C2-X-076, carve#9012: the Markdown export writes a list-table span mark that joins nothing as text (port of
//! carve-js#7083).

use carve::api::{self, Carve, ParseOptions, Tree, extensions};
use carve::export::{self, ExportOptions, Exported};

const SPAN: &str = "table-span-flattened";
const DEMOTED: &str = "table-header-row-demoted";

pub fn core(source: &str) -> Tree {
    api::parse(source, &ParseOptions::default()).unwrap()
}

pub fn claimed(source: &str) -> Tree {
    let mut carve = Carve::new();
    carve
        .register(extensions::list_table(
            extensions::ListTableOptions::default(),
        ))
        .unwrap();
    carve.parse(source, &ParseOptions::default()).unwrap()
}

pub fn export(tree: &Tree) -> Exported {
    export::to_markdown(tree, &ExportOptions::default()).unwrap()
}

pub fn codes(result: &Exported) -> Vec<&str> {
    result.diagnostics.iter().map(|d| d.code.as_str()).collect()
}

fn check(list: &str, native: Option<&str>, output: &str, expected: &[&str]) {
    for tree in [core(list), claimed(list)]
        .into_iter()
        .chain(native.map(core))
    {
        let result = export(&tree);
        assert_eq!(result.output, output, "{list}");
        assert_eq!(codes(&result), expected, "{list}");
    }
}

#[test]
fn a_mark_in_the_first_row_of_its_group_is_text() {
    check(
        "{header-rows=1}\n::: list-table\n- - a\n- - ^\n:::\n",
        Some("|= a |\n| ^ |\n"),
        "| a |\n| --- |\n| ^ |\n",
        &[],
    );
    check(
        "{header-rows=1 header-cols=1}\n::: list-table\n- - a\n- - ^\n:::\n",
        None,
        "| a |\n| --- |\n| ^ |\n",
        &[DEMOTED],
    );
    for attribute in ["footer-rows", "Footer-Rows"] {
        check(
            &format!("{{{attribute}=1}}\n::: list-table\n- - a\n- - ^\n:::\n"),
            None,
            "|  |\n| --- |\n| a |\n| ^ |\n",
            &[],
        );
    }
}

#[test]
fn a_mark_without_a_cell_to_join_is_text() {
    check(
        "{header-rows=1}\n::: list-table\n- - ^\n  - <\n- - <\n  - b\n:::\n",
        Some("|= ^ |= < |\n| < | b |\n"),
        "| ^ |  |\n| --- | --- |\n| < | b |\n",
        &[SPAN],
    );
    check(
        "::: list-table\n- - a\n- - b\n  - ^\n:::\n",
        Some("| a |\n| b | ^ |\n"),
        "|  |  |\n| --- | --- |\n| a |  |\n| b | ^ |\n",
        &[],
    );
}

#[test]
fn a_mark_beside_another_span_is_text() {
    check(
        "::: list-table\n- - a\n  - <\n- - ^\n  - ^\n:::\n",
        Some("| a | < |\n| ^ | ^ |\n"),
        "|  |  |\n| --- | --- |\n| a |  |\n| ^ | ^ |\n",
        &[SPAN],
    );
    check(
        "::: list-table\n- - a\n  - b\n- - ^\n  - <\n:::\n",
        Some("| a | b |\n| ^ | < |\n"),
        "|  |  |\n| --- | --- |\n| a | b |\n|  | < |\n",
        &[SPAN],
    );
}

#[test]
fn a_header_row_in_the_body_starts_a_group() {
    let result = export(&claimed(
        "::: list-table\n- - a\n  - b\n- -{header-row} c\n  - ^\n- - ^\n  - ^\n:::\n",
    ));
    assert_eq!(
        result.output,
        "|  |  |\n| --- | --- |\n| a | b |\n| c | ^ |\n|  |  |\n"
    );
    assert_eq!(codes(&result), [DEMOTED, SPAN, SPAN]);
}
