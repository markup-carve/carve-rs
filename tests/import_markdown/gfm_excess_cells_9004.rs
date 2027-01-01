//! C2-T-085, carve#9004: a GFM body row with more cells than its header is a loss (port of carve-js#7084).

use carve::api::{Carve, DiagnosticCode, Error, Fidelity, ImportFormat, ImportOptions, Imported};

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

#[test]
fn a_lone_cr_does_not_move_the_row_behind_a_reopened_block() {
    let repaired = "[r]: /a\n---\n    code\n\n";
    for table in [
        "| a |\r|---|\n| x | y |\n",
        "| a |\n|---|\r| x | y |\r",
        "| a |\r\n|---|\r\n| x | y |\r\n",
    ] {
        for before in [repaired.to_string(), repaired.replace('\n', "\r")] {
            let input = format!("{before}{table}");
            assert_eq!(
                losses(&input, ImportFormat::Gfm),
                [loss("| x | y |", 2, "y")],
                "{input:?}"
            );
        }
    }
}

#[test]
fn a_row_that_keeps_its_first_cells_is_degraded() {
    let imported = import("| a |\n|---|\n| x | y |\n", ImportFormat::Gfm);
    let entry = imported
        .diagnostics
        .iter()
        .find(|entry| entry.code == "import-structure-repaired")
        .expect("loss");
    let assessment = entry.assessment.as_ref().expect("assessment");
    assert_eq!(assessment.fidelity, Fidelity::Degraded);
    assert_eq!(assessment.source_line, 3);
}

#[test]
fn a_pipe_behind_an_even_backslash_run_counts_as_it_was_read() {
    let keys = pipe_keys();
    for (row, dropped) in [
        (r"| x \\| y |", "y"),
        (r"| x \\\\| y | z |", "y | z"),
        (r"| x \\\| y | z |", "z"),
    ] {
        let input = format!("| a |\n|---|\n{row}\n\n{keys}\n");
        assert_eq!(
            losses(&input, ImportFormat::Gfm),
            [loss(row, 2, dropped)],
            "{input:?}"
        );
    }
    // With a free placeholder the pipe stays in its cell.
    for input in [
        "| a |\n|---|\n| x \\\\| y |\n",
        "| a |\n|---|\n| x \\\\| y |\n\n‖⁑⸗※\n",
    ] {
        assert_eq!(losses(input, ImportFormat::Gfm), [], "{input:?}");
        let source = import(input, ImportFormat::Gfm).source;
        assert!(source.contains('y'), "{source}");
    }
}

/// Every placeholder of an escaped pipe.
fn pipe_keys() -> String {
    ('\u{2016}'..='\u{2027}')
        .chain('\u{2030}'..='\u{205e}')
        .chain('\u{2e00}'..='\u{2e4f}')
        .collect()
}

#[test]
fn a_pipe_in_a_note_label_that_was_read_whole_ends_no_cell() {
    let label = "| [^a\\\\\\|b] |\n|---|\n| x |\n\n| [^a\\\\|b] |\n|---|\n| [^a\\\\|b] |\n\n[^a\\\\|b]: Note.\n";
    let taken = format!("{label}\nq\\\\|r\n\n{}\n", pipe_keys());
    let bare = "| a |\n|---|\n| [^a\\|b] \\\\| [^a|b] |\n\n[^a|b]: N\n";
    for input in [label, taken.as_str(), bare] {
        let imported = import(input, ImportFormat::Gfm);
        let codes: Vec<_> = imported.diagnostics.iter().map(|d| &d.code).collect();
        assert!(
            codes
                .iter()
                .all(|code| **code != "import-structure-repaired"),
            "{input:?}: {codes:?}"
        );
    }
    for (row, dropped) in [
        (r"| [^a\|b] \\| [^a|b] | z |", "z"),
        (r"| [^a\|b] | q z [^a|b] |", "q z [^a|b]"),
        (r"| [^a\|b] | q z [^A|B] |", "q z [^A|B]"),
        (r"| [^a\|b] | [^A|b] | \+ [^a|B] |", r"[^A|b] | \+ [^a|B]"),
    ] {
        let input = format!("| a |\n|---|\n{row}\n\n[^a|b]: N\n");
        assert_eq!(
            losses(&input, ImportFormat::Gfm),
            [loss(row, 2, dropped)],
            "{input:?}"
        );
    }
}

/// The fidelity and confidence of each table, by its line.
fn tables(input: &str) -> Vec<(usize, Fidelity, String)> {
    let mut options = ImportOptions::new(ImportFormat::Gfm);
    options.allow_losses = vec![DiagnosticCode::ImportStructureRepaired];
    let imported = Carve::new()
        .import_document(input, &options)
        .expect("import");
    imported
        .diagnostics
        .iter()
        .filter(|entry| entry.code == "markdown-table")
        .map(|entry| {
            let assessment = entry.assessment.as_ref().expect("assessment");
            (
                assessment.source_line,
                assessment.fidelity.clone(),
                assessment.confidence.to_string(),
            )
        })
        .collect()
}

#[test]
fn a_table_that_lost_cells_is_degraded_also_where_the_loss_is_allowed() {
    let full = "| a |\n|---|\n| 1 |\n\n";
    let short = "| a |\n|---|\n| 1 | 2 |\n";
    let noted = "x[^n]\n\n[^n]: a\n\n    | a |\n    |---|\n    | 1 | 2 |\n";
    let kept = |line| (line, Fidelity::Preserved, "exact".to_string());
    let lost = |line| (line, Fidelity::Degraded, "inferred".to_string());
    for (input, expected) in [
        (short.to_string(), vec![lost(1)]),
        (
            format!("{full}{short}\n{full}"),
            vec![kept(1), lost(5), kept(9)],
        ),
        (format!("{full}{noted}"), vec![kept(1), lost(9)]),
        (
            format!("{full}{}", noted.replacen("x[^n]", "x", 1)),
            vec![kept(1), lost(9)],
        ),
    ] {
        assert_eq!(tables(&input), expected, "{input:?}");
    }
}

#[test]
fn the_ends_of_a_label_stand_in_are_no_pipes() {
    // Every stand-in of a pipe in front of U+203D.
    let held: String = ['\u{2016}', '\u{2051}', '\u{2e17}', '\u{203b}']
        .into_iter()
        .chain('\u{2020}'..='\u{2027}')
        .chain('\u{2030}'..='\u{203c}')
        .collect();
    let row = r"| [a\\|b] | drop |";
    let input = format!("| a |\n|---|\n{row}\n\n{held}\n");
    assert_eq!(
        losses(&input, ImportFormat::Gfm),
        [loss(row, 2, "drop")],
        "{input:?}"
    );
}
