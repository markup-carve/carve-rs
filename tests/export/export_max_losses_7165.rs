//! Port of the last assertion of carve-js 0.1.17
//! `test/markdown-image-alt-text.test.ts`: the Markdown, plain-text and ANSI
//! exports cap their retained losses with `maxLosses` (carve-js#5834,
//! tracked in carve#7165).

use carve::api::{self, Error, ParseOptions};
use carve::export::{self, ExportOptions, Target};

const INPUT: &str = "a ![**alt** _x_](u) `one`{=latex} and `two`{=typst}\n";

fn tree() -> api::Tree {
    api::parse(INPUT, &ParseOptions::default()).unwrap()
}

#[test]
fn max_losses_keeps_the_first_losses_and_counts_the_rest() {
    for &target in export::EXPORT_TARGETS {
        let full = export::export_to(target, &tree(), &ExportOptions::default()).unwrap();
        assert_eq!(full.suppressed_diagnostics, 0);
        let codes: Vec<&str> = full.diagnostics.iter().map(|e| e.code.as_str()).collect();
        assert_eq!(
            codes,
            ["raw-format-dropped", "raw-format-dropped"],
            "{target:?}"
        );
        let capped = export::export_to(target, &tree(), &{
            let mut value = ExportOptions::default();
            value.max_losses = 0;
            value
        })
        .unwrap();
        assert_eq!(capped.output, full.output, "{target:?}");
        assert!(capped.diagnostics.is_empty());
        assert_eq!(capped.suppressed_diagnostics, 2);
    }
}

#[test]
fn strict_losses_counts_the_suppressed_losses() {
    for &target in export::EXPORT_TARGETS {
        let error = export::export_to(target, &tree(), &{
            let mut value = ExportOptions::default();
            value.strict_losses = true;
            value.max_losses = 1;
            value
        })
        .unwrap_err();
        assert_eq!(error.spec_name(), "CarveExportError");
        assert_eq!(
            error.to_string(),
            "the export lost 2 constructs: raw-format-dropped"
        );
        let Error::Export {
            diagnostics,
            suppressed_diagnostics,
            ..
        } = error
        else {
            panic!("{target:?}: {error:?}");
        };
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(suppressed_diagnostics, 1);
    }
}

#[test]
fn export_to_returns_the_capped_record() {
    let written = export::to_markdown(&tree(), &{
        let mut value = ExportOptions::default();
        value.max_losses = 1;
        value
    })
    .unwrap();
    assert_eq!(written.diagnostics.len(), 1);
}

#[test]
fn the_writer_keeps_every_loss() {
    let host = api::Carve::default();
    let written = host
        .writers()
        .get(Target::Markdown.as_str())
        .unwrap()
        .write(&tree(), &api::WriteOptions::default())
        .unwrap();
    assert_eq!(written.diagnostics.len(), 2);
}
