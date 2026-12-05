//! Port of carve-js 0.1.17 `test/djot-note-metadata.test.ts`: Djot import
//! reports the attributes of a footnote definition, which the Djot library
//! drops, at their source line (carve-js#5833, tracked in carve#7166). The
//! cases follow carve-js `import/test/djot-note-attributes-5833.test.ts`.

use carve::api::{self, ImportFormat, ImportOptions, LossOptions};

fn import(input: &str) -> api::Imported {
    api::Carve::default()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
}

/// (code, source line, start, end, fidelity) of each entry.
fn project(input: &str) -> Vec<(String, usize, usize, usize, String)> {
    import(input)
        .diagnostics
        .into_iter()
        .filter(|e| e.code == "import-attribute-dropped")
        .map(|e| {
            let assessment = e.assessment.clone().unwrap_or_else(|| panic!("{e:?}"));
            let range = e.range.unwrap_or_else(|| panic!("{e:?}"));
            assert_eq!(e.channel, "render-loss");
            assert_eq!(e.foreign_type.as_deref(), Some("footnote"));
            (
                e.code.to_string(),
                assessment.source_line,
                range.start_offset,
                range.end_offset,
                assessment.fidelity.as_str().to_string(),
            )
        })
        .collect()
}

fn lost(line: usize, start: usize, end: usize) -> (String, usize, usize, usize, String) {
    (
        "import-attribute-dropped".into(),
        line,
        start,
        end,
        "dropped".into(),
    )
}

fn lines(input: &str) -> Vec<usize> {
    project(input).into_iter().map(|row| row.1).collect()
}

#[test]
fn reports_the_dropped_attribute_of_the_reproduction_and_keeps_the_source() {
    let input = "[^m]: m\n\n {.c}\n [^n]: note\n\n more\n\nx[^n][^m]\n";
    assert_eq!(
        import(input).source,
        "[^m]: m\n\n  more\n\n[^n]: note\n\nx[^n][^m]\n"
    );
    assert_eq!(project(input), [lost(3, 10, 14)]);
}

#[test]
fn reports_one_loss_per_attribute_block_at_its_line() {
    assert_eq!(
        project("{#a}\n{.b}\n[^n]: note\n\nx[^n]\n"),
        [lost(1, 0, 4), lost(2, 5, 9)]
    );
    assert_eq!(lines("x[^n]\n\n{.a}\n{.b}\n[^n]: y\n"), [3, 4]);
    assert_eq!(
        project("é\n\n{.c}\n[^n]: x\n\nx[^n] `c`\n"),
        [lost(3, 4, 8)]
    );
    assert_eq!(
        lines("{.a}\n[^a]: one\n\n{.b}\n[^b]: two\n\nx[^a][^b]\n"),
        [1, 4]
    );
}

#[test]
fn reports_the_attribute_line_not_a_block_right_above_it() {
    assert_eq!(project("# h\n{.c}\n[^n]: note\n\nx[^n]\n"), [lost(2, 4, 8)]);
    assert_eq!(lines("{.a\n .b}\n[^n]: note\n\nx[^n]\n"), [1]);
}

#[test]
fn skips_a_block_of_djot_comments_only() {
    assert_eq!(lines("x[^n]\n\n{%c%}\n{#i}\n[^n]: y\n"), [4]);
    assert!(lines("{%c%}\n[^n]: y\n\nx[^n]\n").is_empty());
    assert_eq!(lines("{.a %c%}\n[^n]: y\n\nx[^n]\n"), [1]);
    let heading_break = "x[^n]\n\n# h\n{%x%}{.y}\n{.a %c%}\n[^n]: y\n";
    assert_eq!(lines(heading_break), [5]);
    assert!(
        import(heading_break)
            .diagnostics
            .iter()
            .any(|e| e.code == "import-whitespace-normalized")
    );
    assert_eq!(lines("{.b}\n{.a %c}\n[^n]: y\n\nx[^n]\n"), [1, 2]);
    assert_eq!(lines("{.a}\n{%c}\n[^n]: y\n\nx[^n]\n"), [1]);
    assert_eq!(lines("{title=\"a\n {b}\n \" .a}\n[^n]: y\n\nx[^n]\n"), [1]);
}

/// carve#7238 (carve-js#6043): every definition reports its blocks once the
/// winning definition of a label carries attributes; an outer one still wins.
#[test]
fn an_outer_definition_wins_over_one_nested_in_it() {
    assert_eq!(
        lines("{.a}\n[^n]: one\n\n {#a}\n [^n]: two\n\nx[^n]\n"),
        [1, 4]
    );
    assert_eq!(
        lines("{.a}\n[^n]: one\n\n{#a}\n[^n]: two\n\nx[^n]\n"),
        [1, 4]
    );
    assert!(lines("[^n]: one\n\n {#a}\n [^n]: two\n\nx[^n]\n").is_empty());
}

#[test]
fn reports_nothing_for_definitions_without_attributes() {
    assert!(project("[^n]: plain\n\nx[^n] `c`\n").is_empty());
    assert!(project("{.c}\npara\n\n[^n]: plain\n\nx[^n]\n").is_empty());
}
