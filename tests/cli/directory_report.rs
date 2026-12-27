//! The report of a folder import. The expected entries are those of carve-js.

use serde_json::Value;
use std::process::Command;

/// The report of a folder that holds `files`.
fn report(name: &str, files: &[(&str, &str)]) -> Value {
    let root = std::env::temp_dir().join(format!("carve-report-{name}-{}", std::process::id()));
    let (source, target) = (root.join("source"), root.join("target"));
    std::fs::create_dir_all(&source).unwrap();
    for (file, text) in files {
        std::fs::write(source.join(file), text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["import", "--from", "gfm", "--directory"])
        .arg(&source)
        .arg("--output")
        .arg(&target)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let report = std::fs::read(target.join("migration-report.json")).unwrap();
    std::fs::remove_dir_all(&root).unwrap();
    serde_json::from_slice(&report).unwrap()
}

#[test]
fn the_report_names_the_format_given_with_from() {
    assert_eq!(report("format", &[("a.md", "x\n")])["sourceFormat"], "gfm");
}

/// The path and message of each `link-fragment-case-rewritten` entry of a file.
fn rewritten(file: &Value) -> Vec<(&str, &str)> {
    file["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["code"] == "link-fragment-case-rewritten")
        .map(|entry| {
            assert_eq!(entry["severity"], "hint");
            assert_eq!(entry["channel"], "parse");
            (
                entry["path"].as_str().unwrap(),
                entry["message"].as_str().unwrap(),
            )
        })
        .collect()
}

#[test]
fn a_rewritten_fragment_has_a_diagnostic() {
    let intro = "Rewrote link fragment #intro to #Intro, the one heading id it matches without regard to case.";
    let report = report(
        "fragment",
        &[
            (
                "a.md",
                "# Intro\n\n[a](#intro) [b](b.md#intro) [c](#Intro) [d](b.md)\n\n\
                 | ![e](#intro) |\n|---|\n\n[f][k] [k]\n\n[k]: #intro\n",
            ),
            ("b.md", "# Intro\n\n# \u{c9}a\n\n[z](#\u{e9}a)\n"),
        ],
    );
    assert_eq!(
        rewritten(&report["files"][0]),
        [
            ("/children/1/children/0", intro),
            ("/children/1/children/2", intro),
            (
                "/children/2/children/0/children/0/children/0/children/0/children/0",
                intro
            ),
            ("/children/4", intro),
        ]
    );
    assert_eq!(
        rewritten(&report["files"][1]),
        [(
            "/children/2/children/0",
            "Rewrote link fragment #\u{e9}a to #\u{c9}a, the one heading id it matches without regard to case."
        )]
    );
    assert_eq!(report["review"], serde_json::json!([]));
}

#[test]
fn a_rewritten_fragment_in_a_deep_document_has_a_diagnostic() {
    let text = format!("# Intro\n\n[x](#intro)\n\n{}deep\n", "> ".repeat(64));
    let report = report("deep", &[("a.md", &text)]);
    let [(path, _)] = rewritten(&report["files"][0])[..] else {
        panic!("{report}");
    };
    assert_eq!(path, "/children/1/children/0");
}
