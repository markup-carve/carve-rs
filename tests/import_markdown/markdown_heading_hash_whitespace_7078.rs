//! The released 0.1 assertion in `tests/a_headings_trailing_hash_run_is_escaped.rs`
//! preserves a tab before the escaped closing hash run (CARVE-P11-044).

use carve::api::{self, Carve, ImportFormat, ImportOptions, LossOptions, Options};
use carve::export::{self, ExportOptions};

fn md(source: &str) -> String {
    export::to_markdown(
        &api::parse(source, &Options::default()).unwrap(),
        &ExportOptions::default(),
    )
    .unwrap()
    .output
}

#[test]
fn authored_whitespace_before_trailing_hashes_is_preserved() {
    let mut variants = 0;
    for container in ["", "> ", "- ", "1. ", "> > ", "> - "] {
        for level in 1..=6 {
            for gap in [" ", "\t", "\t\t", " \t", "\t ", " \t  "] {
                for hashes in ["#", "##", "####"] {
                    for words in ["a", "alpha", "two words", "x9", "title end"] {
                        let source =
                            format!("{container}{} {words}{gap}{hashes}\n", "=".repeat(level));
                        let expected =
                            format!("{container}{} {words}{gap}\\{hashes}\n", "#".repeat(level));
                        assert_eq!(md(&source), expected, "{source:?}");
                        variants += 1;
                    }
                }
            }
        }
    }
    assert_eq!(variants, 3240);
}

#[test]
fn escaped_hashes_round_trip_through_gfm_import() {
    let host = Carve::new();
    for gap in [" ", "\t", "\t\t", " \t", "\t ", " \t  "] {
        let source = format!("= a{gap}##\n");
        let markdown = md(&source);
        let imported = host
            .import_from(
                &markdown,
                ImportFormat::Gfm,
                &ImportOptions::default(),
                &LossOptions::default(),
            )
            .unwrap();
        let original_html = api::render(&source, &Options::default()).unwrap();
        let imported_html = host
            .render_tree(&imported.tree, &Options::default())
            .unwrap();
        assert_eq!(imported_html, original_html, "{source:?}");
    }
}
