//! C2-T-085, carve#9004: a GFM body row with more cells than its header is a loss (port of carve-js#7084).

use carve::api::{Carve, DiagnosticCode, Error, ImportFormat, ImportOptions, Imported};

const HEAD: &str = "| a | b |\n|---|---|\n";

fn import(input: &str, from: ImportFormat) -> Imported {
    Carve::new()
        .import_document(input, &ImportOptions::new(from))
        .expect("import")
}

/// The source of each reported row and its message.
fn losses(input: &str, from: ImportFormat) -> Vec<(String, String)> {
    import(input, from)
        .diagnostics
        .iter()
        .filter(|entry| entry.channel == "render-loss")
        .map(|entry| {
            assert_eq!(entry.code, "import-structure-repaired", "{input:?}");
            assert_eq!(entry.severity, "warning", "{input:?}");
            assert_eq!(entry.foreign_type.as_deref(), Some("tableRow"));
            let range = entry.range.as_ref().expect("range");
            let row = input
                .get(range.start_offset..range.end_offset)
                .expect("row");
            (row.into(), entry.message.clone())
        })
        .collect()
}

fn loss(row: &str, number: usize, dropped: &str) -> (String, String) {
    let message = format!("Table row {number} has more cells than its header; dropped: {dropped}");
    (row.into(), message)
}

#[test]
fn a_bare_pipe_in_a_code_span_is_reported_and_the_table_stays() {
    let input = format!("{HEAD}| 1 | `x | y` |\n");
    let imported = import(&input, ImportFormat::Gfm);
    assert_eq!(imported.source, "|= a |= b |\n| 1 | `x |\n");
    assert_eq!(
        losses(&input, ImportFormat::Gfm),
        [loss("| 1 | `x | y` |", 2, "y`")]
    );
}

#[test]
fn each_such_row_gives_one_loss_with_its_dropped_cells() {
    let input = format!("{HEAD}| 1 | 2 | 3 | 4 |\n| 5 |\n6 | 7 | 8\n| 9 | 10 |\n");
    assert_eq!(
        import(&input, ImportFormat::Gfm).source,
        "|= a |= b |\n| 1 | 2 |\n| 5 | |\n| 6 | 7 |\n| 9 | 10 |\n"
    );
    assert_eq!(
        losses(&input, ImportFormat::Gfm),
        [
            loss("| 1 | 2 | 3 | 4 |", 2, "3 | 4"),
            loss("6 | 7 | 8", 4, "8")
        ]
    );
}

#[test]
fn a_loss_names_the_authored_row_and_text() {
    let one = loss("| 1 | 2 |", 2, "2");
    let cases = [
        (
            "ü\n\n> | a |\n> |---|\n> | ü | ß |  \n",
            vec![loss("| ü | ß |", 2, "ß")],
        ),
        (
            "- x\n\n  | a |\n  |---|\n  | 1 | 2 | \t\n",
            vec![one.clone()],
        ),
        ("| a |\n|---|\n   | 1 | 2 |\n", vec![one.clone()]),
        ("| a |\n|---|\n| 1 | |\n", vec![loss("| 1 | |", 2, "")]),
        (
            "| a |\n|---|\n| 1 | 2 | | 4 |\n",
            vec![loss("| 1 | 2 | | 4 |", 2, "2 |  | 4")],
        ),
        ("| a |\n|---|\n| 1 | 2", vec![loss("| 1 | 2", 2, "2")]),
        ("\u{feff}| a |\n|---|\n| 1 | 2 |\n", vec![one.clone()]),
        ("| a |\r\n|---|\r\n| 1 | 2 |\r\n", vec![one.clone()]),
        (
            "---\nt: 1\n---\n\n| a |\n|---|\n| 1 | 2 |\n",
            vec![one.clone()],
        ),
        (
            "x\n\n[^n]: a\n\n    | a |\n    |---|\n    | 1 | 2 |\n",
            vec![one.clone()],
        ),
        (
            "| a |\n|---|\n| 1 | 2 |\n\n| a |\n|---|\n| 1 |\n| 3 | 4 |\n",
            vec![one.clone(), loss("| 3 | 4 |", 3, "4")],
        ),
        (
            "[^n]: a\n\n    | a |\n    |---|\n    | 1 | 2 |\n\nx[^n]\n\n| a |\n|---|\n| 3 | 4 |\n",
            vec![one, loss("| 3 | 4 |", 2, "4")],
        ),
        // A repeated note is dropped as a whole.
        (
            "[^n]: a\n\nx[^n]\n\n[^n]: b\n\n    | a |\n    |---|\n    | 1 | 2 |\n",
            vec![loss("| 1 | 2 |", 2, "2")],
        ),
        (
            "| a |\n|---|\n| 1\\\\|1 | `2\\\\|2` | [x\\|y] |\n\n[x\\|y]: /u\n",
            vec![loss(
                "| 1\\\\|1 | `2\\\\|2` | [x\\|y] |",
                2,
                "`2\\\\|2` | [x\\|y]",
            )],
        ),
    ];
    for (input, expected) in cases {
        assert_eq!(losses(input, ImportFormat::Gfm), expected, "{input:?}");
    }
}

#[test]
fn nothing_is_reported_where_no_cell_is_dropped() {
    let escaped = format!("{HEAD}| 1 | `x \\| y` |\n| 2 |\n");
    let fenced = "```\n| a |\n|---|\n| 1 | 2 |\n```\n";
    let table = "| a |\n|---|\n| 1 | 2 |\n";
    for (input, from) in [
        (escaped.as_str(), ImportFormat::Gfm),
        (fenced, ImportFormat::Gfm),
        (table, ImportFormat::Markdown),
    ] {
        assert_eq!(losses(input, from), [], "{input:?}");
    }
}

#[test]
fn strict_losses_refuses_the_import() {
    let input = format!("{HEAD}| 1 | 2 | 3 |\n");
    let mut options = ImportOptions::new(ImportFormat::Gfm);
    options.strict_losses = true;
    for max_losses in [100, 0] {
        options.max_losses = max_losses;
        let Err(Error::Render { diagnostics, .. }) = Carve::new().import_document(&input, &options)
        else {
            panic!("maxLosses {max_losses}");
        };
        assert_eq!(diagnostics.len(), 1);
    }
    options.allow_losses = vec![DiagnosticCode::ImportStructureRepaired];
    let allowed = Carve::new()
        .import_document(&input, &options)
        .expect("allowed");
    assert_eq!(allowed.source, "|= a |= b |\n| 1 | 2 |\n");
}
