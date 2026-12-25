//! The captions of the blocks in the cells of a list table, in the Markdown export.

use carve::api::{Carve, ParseOptions, extensions};
use carve::export::{self, ExportOptions, Target};

#[test]
fn a_caption_stands_behind_its_block() {
    let cases = [
        (
            "a quote and an image",
            "- - > q\n    ^ Source: Kant\n  - ![i](x.png)\n    ^ Figure one\n",
            "| q Source: Kant | ![i](x.png) Figure one |\n",
            2,
        ),
        (
            "a code block between blocks",
            "- - a\n\n    ```\n    c\n    ```\n    ^ Cap *b*\n\n    d\n  - x\n",
            "| a c Cap **b** d | x |\n",
            1,
        ),
        (
            "a block in a nested list",
            "- - - > q\n      ^ deep\n  - x\n",
            "| q deep | x |\n",
            1,
        ),
        (
            "a cell that keeps its blocks",
            "- - ```\n    c\n    ```\n    ^ Listing #: L\n\n    |= a |\n    | b |\n  - x\n",
            "| c Listing 1: L \\| a \\| \\| --- \\| \\| b \\| | x |\n",
            1,
        ),
        (
            "numbers",
            "- - ```\n    c\n    ```\n    ^ Listing #: L\n  - ```\n    d\n    ```\n    ^ Listing #: M\n",
            "| c Listing 1: L | d Listing 2: M |\n",
            2,
        ),
    ];
    let mut listed = Carve::new();
    listed
        .register(extensions::list_table(
            extensions::ListTableOptions::default(),
        ))
        .unwrap();
    for (name, rows, expected, losses) in cases {
        for carve in [&listed, &Carve::new()] {
            let source = format!("::: list-table\n{rows}:::\n");
            let tree = carve.parse(&source, &ParseOptions::default()).unwrap();
            let written =
                export::export_to(Target::Markdown, &tree, &ExportOptions::default()).unwrap();
            let expected = format!("|  |  |\n| --- | --- |\n{expected}");
            assert_eq!(written.output, expected, "{name}");
            let codes: Vec<_> = written
                .diagnostics
                .iter()
                .map(|d| d.code.as_str())
                .collect();
            assert_eq!(codes, vec!["markdown-caption-flattened"; losses], "{name}");
        }
    }
}
