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
