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
    let (source, html) = import("- : `A\n\n    B`\n\n    desc\n");
    assert_eq!(source, "- :: `A`\n  : B`\n\n    desc\n");
    assert_eq!(
        html,
        "<ul>\n  <li>\n    <dl>\n      <dt><code>A</code></dt>\n      <dd>\n        <p>B`</p>\n        <p>desc</p>\n      </dd>\n    </dl>\n  </li>\n</ul>"
    );
}

#[test]
fn five_hosted_definitions_from_the_0_1_assertion_keep_the_boundary() {
    let inputs = [
        "- : `A\n\n    B`\n\n    desc",
        "- : `A\n\n    B`\n\n    `d\n    e`",
        "> - : `A\n>\n>     B`\n>\n>     desc",
        "1. : `A\n\n     B`\n\n     desc",
        "::: box\n- : `A\n\n    B`\n\n    desc\n:::",
    ];
    for input in inputs {
        let (source, html) = import(input);
        assert!(
            html.contains("<dt><code>A</code></dt>"),
            "{input:?}: {html}"
        );
        assert!(html.contains("<p>B`</p>"), "{input:?}: {html}");
        assert!(html.matches("<p>").count() >= 2, "{input:?}: {html}");
        assert_eq!(
            Carve::new()
                .render(&source, &Options::default())
                .expect("the written source renders"),
            html,
            "{input:?}: {source}"
        );
    }
}

// carve-rs#5218: as carve-js (carve-js#5823), only a lone backtick stays text; longer empty code is dropped.
#[test]
fn empty_djot_code_keeps_only_a_lone_backtick() {
    let (written, _) = import("a `\n");
    assert_eq!(written, "a `\n");
    for marker in ["``", "```", "````"] {
        let input = format!("a {marker}\n");
        let (written, _) = import(&input);
        assert_eq!(written, "a\n", "{input:?}");
    }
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
            let (written, html) = import(&source);
            let reread = Carve::new()
                .render(&written, &Options::default())
                .expect("the written source renders");
            assert_eq!(reread, html, "{source:?}: {written}");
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
