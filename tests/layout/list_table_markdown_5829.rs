//! Port of carve-js 0.1.17 `test/a-table-whose-cells-hold-blocks-imports-as-a-list-table.test.ts`
//! (carve-js#5829): Markdown export writes a list table as a pipe table.

use carve::api::{Carve, ParseOptions, extensions};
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
fn keeps_column_alignment_and_headers() {
    assert_eq!(
        markdown("{aligns=\"right\" header-cols=1}\n::: list-table\n- - a\n  -{header} b\n:::"),
        "| a | b |\n| ---: | --- |\n"
    );
}

#[test]
fn keeps_the_group_label_and_caption() {
    assert_eq!(
        markdown("::: list-table \"Caption\" [group]\n- - A\n  - B\n:::"),
        "**group**\n\n|  |  |\n| --- | --- |\n| A | B |\n\nCaption\n"
    );
}

#[test]
fn flattens_a_block_cell() {
    assert_eq!(
        markdown("::: list-table\n- - a\n  - > block\n  - b\n:::"),
        "|  |  |  |\n| --- | --- | --- |\n| a | block | b |\n"
    );
}

#[test]
fn keeps_all_nested_cell_content_from_0_1() {
    for (source, expected) in [
        (
            "::: list-table\n- - a\n    - nested\n:::\n",
            "|  |\n| --- |\n| a nested |\n",
        ),
        (
            "::: list-table\n- - a\n    ```\n    code\n    ```\n:::\n",
            "|  |\n| --- |\n| a code |\n",
        ),
    ] {
        assert_eq!(markdown(source), expected, "{source}");
    }
}
