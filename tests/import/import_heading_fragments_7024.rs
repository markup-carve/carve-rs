//! Port of carve-js 0.1.17 test/markdown-heading-fragments.test.ts
//! and test/a-markdown-destination-keeps-non-ascii.test.ts for carve#7024.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};
use serde_json::{Value, json};

fn import(source: &str) -> (String, Vec<Value>) {
    let imported = Carve::new()
        .import_from(
            source,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    let record = imported
        .diagnostics
        .iter()
        .map(|entry| serde_json::to_value(entry).unwrap())
        .collect();
    (imported.source, record)
}

#[test]
fn unique_heading_fragment_is_rewritten_with_a_fixup() {
    let (source, diagnostics) = import("# Install Steps\n\n[steps](#install-steps)\n");
    assert_eq!(source, "= Install Steps\n\n[steps](#Install-Steps)\n");
    assert!(diagnostics.contains(&json!({
        "code": "link-fragment-case-rewritten",
        "severity": "hint",
        "channel": "parse",
        "path": "/children/1/children/0",
        "message": "Rewrote link fragment #install-steps to #Install-Steps, the one heading id it matches without regard to case."
    })));
    let html = carve::api::render(&source, &carve::api::Options::default()).unwrap();
    assert_eq!(
        html,
        "<section id=\"Install-Steps\">\n  <h1>Install Steps</h1>\n  <p><a href=\"#Install-Steps\">steps</a></p>\n</section>"
    );
}

#[test]
fn exact_rendered_targets_and_ambiguous_headings_win() {
    let cases = [
        ("# Twin\n\n# twin\n\n[x](#TWIN)\n", "[x](#TWIN)"),
        (
            "# Install Steps\n\n<a id=\"install-steps\"></a>\n\n[x](#install-steps)\n",
            "[x](#install-steps)",
        ),
        (
            "# Fn1\n\nnote[^1] [note](#fn1)\n\n[^1]: body\n",
            "[note](#fn1)",
        ),
        ("# Foo\n\n# Foo\n\n[x](#foo-2)\n", "[x](#foo-2)"),
        ("# Install Steps\n\n[x](#missing)\n", "[x](#missing)"),
    ];
    for (input, unchanged) in cases {
        let (source, diagnostics) = import(input);
        assert!(source.contains(unchanged), "{input:?}: {source:?}");
        assert!(
            diagnostics
                .iter()
                .all(|entry| entry["code"] != "link-fragment-case-rewritten"),
            "{input:?}: {diagnostics:?}"
        );
    }
}

#[test]
fn unicode_and_nested_heading_fragments_use_real_ids() {
    let cases = [
        ("# Über Uns\n\nSee [a](#über-uns).\n", "[a](#Über-Uns)"),
        (
            "> # Quote Head\n\n[quote](#quote-head)\n",
            "[quote](#Quote-Head)",
        ),
    ];
    for (input, expected) in cases {
        let (source, diagnostics) = import(input);
        assert!(source.contains(expected), "{input:?}: {source:?}");
        assert!(
            diagnostics
                .iter()
                .any(|entry| entry["code"] == "link-fragment-case-rewritten"),
            "{input:?}: {diagnostics:?}"
        );
    }
}

#[test]
fn directory_import_leaves_links_for_its_cross_file_audit() {
    let imported = carve::api::try_migrate_markdown_for_directory(
        "# Install Steps\n\n[steps](#install-steps)\n",
    )
    .unwrap();
    assert_eq!(
        imported.source,
        "= Install Steps\n\n[steps](#install-steps)\n"
    );
    assert!(
        imported
            .diagnostics
            .iter()
            .all(|entry| entry.code != "link-fragment-case-rewritten")
    );
}

#[test]
fn reference_style_link_is_repaired_after_gfm_resolution() {
    let (source, diagnostics) = import("# Install Steps\n\n[steps][go]\n\n[go]: #install-steps\n");
    assert!(source.contains("[go]: #install-steps"), "{source:?}");
    assert!(
        diagnostics
            .iter()
            .all(|entry| entry["code"] != "link-fragment-case-rewritten")
    );
}

#[test]
fn five_hundred_heading_fragment_variants() {
    let headings = [
        "Install Steps",
        "Quick Start",
        "Über Uns",
        "Read Me",
        "API Guide",
    ];
    let containers = ["# {h}\n", "> # {h}\n", "> > ## {h}\n", "- item\n  # {h}\n"];
    let siblings = ["", "Before.\n\n", "***\n\n", "# Other\n\n", "After.\n\n"];
    let labels = ["steps", "go", "see", "here", "link"];
    let mut checked = 0;
    for heading in headings {
        let id = heading.replace(' ', "-");
        for container in containers {
            let head = container.replace("{h}", heading);
            for sibling in siblings {
                for label in labels {
                    let input = format!("{head}\n{sibling}[{label}](#{})\n", id.to_lowercase());
                    let (source, diagnostics) = import(&input);
                    assert!(
                        source.contains(&format!("[{label}](#{id})")),
                        "{input:?}: {source:?}"
                    );
                    assert_eq!(
                        diagnostics
                            .iter()
                            .filter(|entry| entry["code"] == "link-fragment-case-rewritten")
                            .count(),
                        1,
                        "{input:?}: {diagnostics:?}"
                    );
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 500);
}
