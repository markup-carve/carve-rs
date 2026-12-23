//! `build/clause_cases.rs` reads both layouts of the clause cases of a specification.
#[path = "../build/clause_cases.rs"]
mod clause_cases;

use std::path::{Path, PathBuf};

fn conformance(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    for (file, text) in files {
        let path = dir.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

#[test]
fn a_single_file_of_an_older_pin_stays_as_it_stands() {
    let text = r#"{ "cases": [{ "id": "CC-010" }, { "id": "CC-002" }] }"#;
    let dir = conformance("clause-cases-single", &[("clause-cases.json", text)]);
    let source = clause_cases::source(&dir).unwrap();
    assert_eq!(clause_cases::merged(&source), text);
}

#[test]
fn split_files_merge_by_case_number_and_keep_each_case_text() {
    let deep = format!("{}{}", "[".repeat(300), "]".repeat(300));
    let blocks =
        format!(r#"{{ "cases": [{{"id": "CC-002", "tree": {deep}}}, {{"id": "CC-1000"}}] }}"#);
    let dir = conformance(
        "clause-cases-split",
        &[
            ("clause-cases/C2-B-001.json", &blocks),
            (
                "clause-cases/C2-W-001.json",
                r#"{ "cases": [{"z": 1, "id": "CC-010"}] }"#,
            ),
        ],
    );
    let source = clause_cases::source(&dir).unwrap();
    assert_eq!(
        clause_cases::merged(&source),
        format!(
            "{{\"cases\":[{{\"id\": \"CC-002\", \"tree\": {deep}}},\n{{\"z\": 1, \"id\": \"CC-010\"}},\n{{\"id\": \"CC-1000\"}}]}}\n"
        )
    );
}

#[test]
fn a_package_without_the_corpus_has_no_source() {
    assert_eq!(
        clause_cases::source(&conformance("clause-cases-none", &[])),
        None
    );
}
