//! carve#7051: a backtick of a quoted title in a cell pairs with one in a later
//! cell (C2-B-169) unless it is escaped. Ports the 0.1.14 row 105 of
//! `tests/fixtures/markdown-native-destinations.json` and carve-js
//! `test/write-cell-title-backtick-7051.test.ts`.

use carve::api::{Carve, FormatOptions, ImportFormat, ImportOptions, LossOptions, Options};

fn fmt(input: &str) -> String {
    Carve::new()
        .format(input, &FormatOptions::default())
        .unwrap()
}

fn cells(source: &str) -> usize {
    let html = Carve::new().render(source, &Options::default()).unwrap();
    html.matches("<th ").count()
        + html.matches("<th>").count()
        + html.matches("<td ").count()
        + html.matches("<td>").count()
}

#[test]
fn keeps_the_escape_that_keeps_the_columns() {
    for source in [
        "|= [a](/x \"t\\`\") |= `b` |\n",
        "|= ![a](/x \"t\\`\") |= `b` |\n",
        "|= [a](/x \"t\\`\") |= b |= `c` |\n",
        "| a | b |\n+ [a](/x \"t\\`\") | `b` |\n",
    ] {
        assert_eq!(fmt(source), source, "{source:?}");
        assert_eq!(cells(&fmt(source)), cells(source), "{source:?}");
    }
}

#[test]
fn writes_a_title_backtick_that_pairs_with_nothing_as_it_is() {
    assert_eq!(
        fmt("|= [a](/x \"t\\`\") |= b |\n"),
        "|= [a](/x \"t`\") |= b |\n"
    );
    assert_eq!(fmt("[a](/x \"t\\`\") `b`\n"), "[a](/x \"t`\") `b`\n");
    assert_eq!(
        fmt("|= [a](/x \"\\`t\\`\") |= `b` |\n"),
        "|= [a](/x \"`t`\") |= `b` |\n"
    );
}

#[test]
fn gfm_import_keeps_both_header_cells() {
    let imported = Carve::new()
        .import_from(
            "| [a](/x \"t`\") | `b` |\n|---|---|\n",
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source;
    assert_eq!(imported, "|= [a](/x \"t\\`\") |= `b` |\n");
    assert_eq!(cells(&imported), 2);
}
