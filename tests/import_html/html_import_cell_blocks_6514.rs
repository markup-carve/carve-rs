//! carve-rs#6514: beside a cell whose blocks a pipe table cannot hold, the other rows keep the escapes they need, and the
//! cell is reported once.

use carve::api::{self, Carve, FormatOptions, ImportOptions};

fn check(rows: &str, source: &str, lost: &[&str]) {
    let html = format!("<table>{rows}</table>");
    let imported = api::import_document(&html, &ImportOptions::default()).unwrap();
    assert_eq!(imported.source, source, "{html}");
    let reports = imported.diagnostics.iter();
    let reports: Vec<_> = reports
        .filter(|entry| entry.code == "structure-unspellable")
        .filter_map(|entry| entry.path.as_deref())
        .collect();
    assert_eq!(reports, lost, "{html}");
    let formatted = Carve::new().format(source, &FormatOptions::default());
    assert_eq!(formatted.unwrap(), source, "{html}");
}

const CELL: &str = "/children/0/children/0/children/0/children/0";

#[test]
fn rows_beside_a_lost_cell_keep_their_escapes() {
    let lossy = "<tr><td><p>a</p><p>b</p></td><td>x</td></tr>";
    for (cells, line) in [
        ("<td>~x~</td><td>=x=</td>", "| \\~x~ | \\=x= |"),
        ("<td>*b* it's</td><td>a|b</td>", "| \\*b* it\\'s | a\\|b |"),
        ("<td>`</td><td>` <code>c</code></td>", "| \\` | \\` `c` |"),
        (
            "<td><code>k_0</code></td><td>a <b>b</b> c</td>",
            "| `k_0` | a *b* c |",
        ),
    ] {
        check(
            &format!("{lossy}<tr>{cells}</tr>"),
            &format!("| a b | x |\n{line}\n"),
            &[CELL],
        );
    }
}

/// The text of the lost blocks takes its escapes too.
#[test]
fn the_text_of_a_lost_cell_is_escaped() {
    check(
        "<tr><td><p>~x~</p><p>=x= <i>c </i></p></td><td>~x~</td></tr>",
        "| \\~x~ \\=x= {/c /} | \\~x~ |\n",
        &[CELL],
    );
}
