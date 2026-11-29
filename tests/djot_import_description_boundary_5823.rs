//! Port of carve-js 0.1.17 `test/a-djot-unclosed-code-in-a-hosted-definition-imports.test.ts`.
//! The blank before a later description paragraph survives import even when a tight list wraps
//! the definition (carve-js#5823).

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options, WriteOptions};

fn import(source: &str) -> (String, String) {
    let carve = Carve::new();
    let imported = carve
        .import_from(
            source,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("Djot import succeeds");
    let written = carve
        .write_with_diagnostics(&imported.tree, &WriteOptions::default())
        .expect("the imported tree writes")
        .output;
    let html = carve
        .render_tree(&imported.tree, &Options::default())
        .expect("the imported tree renders");
    (written, html)
}

#[test]
fn unclosed_code_in_a_hosted_description_keeps_two_paragraphs() {
    assert_eq!(
        import("- : `A\n\n    B`\n\n    desc\n").0,
        "- :: `A`\n  : B`\n\n    desc\n"
    );
}

#[test]
fn generated_hosted_descriptions_keep_their_paragraphs() {
    // Five ordinary hosts, 100 text and sibling variations each.
    let hosts = [
        ("", "", "-", "    "),
        ("", "> ", "-", "    "),
        ("", "> > ", "-", "    "),
        ("", "", "*", "    "),
        ("", "> > > ", "-", "    "),
    ];
    for (host, quote, marker, indent) in hosts {
        for n in 0..100 {
            let source = format!(
                "{host}{quote}{marker} : `A{n}\n{quote}\n{quote}{indent}B{n}`\n{quote}\n{quote}{indent}desc{n}\n{}",
                if n % 2 == 0 {
                    format!("{quote}{marker} sibling{n}\n")
                } else {
                    String::new()
                }
            );
            let (_, html) = import(&source);
            assert!(
                html.contains(&format!("<p>B{n}`</p>")),
                "{source:?}: {html}"
            );
            assert!(
                html.contains(&format!("<p>desc{n}</p>")),
                "{source:?}: {html}"
            );
        }
    }
}
