//! carve#7167: the 0.1.18 carve-php `ATableWhoseCellsHoldBlocksImportsAsAListTableTest`
//! shapes, as 0.1.17 wrote them (port of carve-js#5943).

use carve::api::{self, Carve, ParseOptions, extensions};
use carve::export::{self, ExportOptions};

fn markdown(source: &str) -> String {
    let mut carve = Carve::new();
    carve
        .register(extensions::list_table(
            extensions::ListTableOptions::default(),
        ))
        .unwrap();
    let tree = carve.parse(source, &ParseOptions::default()).unwrap();
    export::to_markdown(&tree, &ExportOptions::default())
        .unwrap()
        .output
}

#[test]
fn keeps_an_escaped_caret_cell_as_text() {
    let source = "{header-rows=1}\n::: list-table \"Steps\"\n- - Step\n  - Detail\n- -{header} 1\n\n  - Install.\n\n    ```\n    npm i\n    ```\n- - \\^\n  - <\n:::\n";
    assert_eq!(
        markdown(source),
        "| Step | Detail |\n| --- | --- |\n| 1 | Install. npm i |\n| ^ |  |\n\nSteps\n"
    );
}

#[test]
fn reads_every_list_of_a_row_as_cells() {
    assert_eq!(
        markdown("::: list-table [Lbl]\n- - a\n  - b\n\n  1. c\n  2. d\n:::\n"),
        "**Lbl**\n\n|  |  |  |  |\n| --- | --- | --- | --- |\n| a | b | c | d |\n"
    );
}

#[test]
fn joins_a_block_after_a_row_list_to_the_cell_before_it() {
    assert_eq!(
        markdown("::: list-table\n- - a\n  - b\n\n  tail\n:::\n"),
        "|  |  |\n| --- | --- |\n| a | b tail |\n"
    );
}

#[test]
fn writes_one_space_between_a_code_block_and_the_block_after_it() {
    assert_eq!(
        markdown("::: list-table\n- - a\n\n    ```\n    x\n\n      y\n    ```\n\n  tail\n:::\n"),
        "|  |\n| --- |\n| a x    y tail |\n"
    );
}

#[test]
fn writes_the_table_without_the_extension_registered() {
    let tree = api::parse(
        "::: list-table\n- - a\n  - b\n:::\n",
        &ParseOptions::default(),
    )
    .unwrap();
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .unwrap()
            .output,
        "|  |  |\n| --- | --- |\n| a | b |\n"
    );
}

#[test]
fn keeps_a_div_whose_row_starts_with_a_paragraph_a_container() {
    assert_eq!(markdown("::: list-table\n- a\n:::\n"), "- a\n");
}
