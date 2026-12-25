use carve::api::{self, Carve, ParseOptions, TreeReadOptions, extensions};
use carve::export::{self, ExportOptions, Target};

#[test]
fn headings_and_notes_in_the_blocks_of_an_extension_count() {
    let mut carve = Carve::new();
    for bundle in [
        extensions::list_table(extensions::ListTableOptions::default()),
        extensions::details(extensions::DetailsOptions::default()),
        extensions::spoiler(extensions::SpoilerOptions::default()),
    ] {
        carve.register(bundle).unwrap();
    }
    let cases = [
        (
            "::: list-table\n- - {#a}\n    = X\n:::\n\n:: t\n: {#a}\n  = Y\n\n</#a>\n",
            "|  |\n| --- |\n| X |\n\n**t**\n\n# Y\n\nX\n",
        ),
        (
            "::: list-table\n- - = H\n:::\n\n= H\n\n= H\n\n</#H> </#H-2> </#H-3>\n",
            "|  |\n| --- |\n| H |\n\n# H\n\n# H\n\nH [H](#h) [H](#h-1)\n",
        ),
        (
            "> ::: list-table\n> - - ::: list-table\n>     - - {#a}\n>         = X\n>     :::\n> :::\n\n{#a}\n= Y\n\n</#a>\n",
            "> |  |\n> | --- |\n> | \\|  \\| \\| --- \\| \\| X \\| |\n\n# Y\n\nX\n",
        ),
        (
            "::: details\n{#a}\n= X\n:::\n\n{#a}\n= Y\n\n</#a>\n",
            "# X\n\n# Y\n\n[X](#x)\n",
        ),
        (
            "::: spoiler\n= H\n:::\n\n= H\n\n</#H> </#H-2>\n",
            "# H\n\n# H\n\n[H](#h) [H](#h-1)\n",
        ),
        (
            "x[^n]\n\n= H\n\n[^n]: ::: details\n      = H\n      :::\n\n</#H> </#H-2>\n",
            "x[^n]\n\n# H\n\n[H](#h) [H](#h-1)\n\n[^n]: # H\n",
        ),
        (
            "::: list-table \"C^[cap]\"\n- - q^[one]\n:::\n",
            "|  |\n| --- |\n| q[^1] |\n\nC[^2]\n\n[^1]: one\n[^2]: cap\n",
        ),
        (
            "::: details \"More\"\n= H\n:::\n\n= H-1\n\n{#z}\n= H\n\n[go](#z)\n",
            "**More**\n\n# H\n\n# H-1\n\n# H\n\n[go](#h-2)\n",
        ),
    ];
    for (source, expected) in cases {
        let tree = carve.parse(source, &ParseOptions::default()).unwrap();
        let written =
            export::export_to(Target::Markdown, &tree, &ExportOptions::default()).unwrap();
        assert_eq!(written.output, expected, "{source:?}");
    }
}

#[test]
fn a_heading_on_one_line_gets_no_anchor() {
    let blocks = [
        (
            r#"{"type":"table","columns":[{"type":"table_column"}],"children":[{"type":"table_body","children":[{"type":"table_row","children":[{"type":"table_cell","header":false,"children":[{"type":"heading","level":1,"attrs":{"id":"a"},"children":[{"type":"text","value":"X"}]}]}]}]}]}"#,
            "|  |\n| --- |\n| # X |\n\n# Y\n\nX\n",
        ),
        (
            r#"{"type":"block_quote","children":[{"type":"paragraph","children":[{"type":"text","value":"q"}]}],"caption":{"type":"caption","children":[{"type":"heading","level":1,"attrs":{"id":"a"},"children":[{"type":"text","value":"X"}]}]}}"#,
            "> q\n\n\\# X\n\n# Y\n\nX\n",
        ),
    ];
    for (block, expected) in blocks {
        let source = [
            r#"{"type":"document","astVersion":"3.0","stages":["referenceResolution"],"children":["#,
            block,
            r##",{"type":"heading","level":1,"attrs":{"id":"a"},"children":[{"type":"text","value":"Y"}]},{"type":"paragraph","children":[{"type":"xref","key":"a","namespace":"heading","href":"#a"}]}]}"##,
        ]
        .concat();
        let tree = api::decode_tree(&source, &TreeReadOptions::default()).unwrap();
        let written =
            export::export_to(Target::Markdown, &tree, &ExportOptions::default()).unwrap();
        assert_eq!(written.output, expected, "{block}");
    }
}
