//! Executable portions of the staged C2-T-063 to C2-T-069 corpus.

use carve::api::{self, MergeResult, ParseOptions, SourcePatchResult};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::process::Command;

#[derive(Deserialize)]
struct Cases {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    draft_id: String,
    kind: String,
    input: Option<Triple>,
    source: Option<String>,
    target_source: Option<String>,
    expected_source: Option<String>,
    expected_conflict: Option<Conflict>,
    expected_edit_count: Option<usize>,
    edits: Option<Vec<api::SourceEdit>>,
    source_fingerprint: Option<String>,
    source_bytes: Option<usize>,
    version: Option<u8>,
    expected_error: Option<ExpectedError>,
    options: Option<CaseOptions>,
    files: Option<BTreeMap<String, String>>,
    args: Option<Vec<String>>,
    expected_status: Option<i32>,
    expected_stdout: Option<String>,
    expected_stderr_category: Option<String>,
    expected_stderr: Option<String>,
    expected_stdout_prefix: Option<String>,
    expected_readback_source: Option<String>,
}

#[derive(Deserialize)]
struct Triple {
    base: String,
    ours: String,
    theirs: String,
}

#[derive(Deserialize)]
struct Conflict {
    path: String,
    reason: String,
}

#[derive(Deserialize)]
struct ExpectedError {
    path: String,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CaseOptions {
    align_tables: Option<bool>,
    normalize: Option<bool>,
}

fn cases() -> Cases {
    serde_json::from_str(include_str!(
        "../../spec-conformance/merge-source-patch.json"
    ))
    .unwrap()
}

#[test]
fn staged_merge_cases_with_inputs() {
    let host = api::Carve::default();
    for case in cases().cases.iter().filter(|case| case.kind == "mergeTree") {
        if case.draft_id == "M07" {
            continue;
        } // The staged input omits the host ids.
        let Some(input) = &case.input else { continue };
        let base = api::parse(input.base.as_str(), &ParseOptions::default()).unwrap();
        let ours = api::parse(input.ours.as_str(), &ParseOptions::default()).unwrap();
        let theirs = api::parse(input.theirs.as_str(), &ParseOptions::default()).unwrap();
        let result =
            api::merge_tree(&base, &ours, &theirs, &api::TreeReadOptions::default()).unwrap();
        if let Some(expected) = &case.expected_conflict {
            let MergeResult::Conflicted(conflicts) = result else {
                panic!("{} should conflict", case.draft_id)
            };
            assert!(
                conflicts
                    .iter()
                    .any(|conflict| conflict.path == expected.path
                        && serde_json::to_string(&conflict.reason).unwrap()
                            == format!("\"{}\"", expected.reason)),
                "{}: {conflicts:?}",
                case.draft_id
            );
        } else if let Some(expected) = &case.expected_source {
            let MergeResult::Merged(tree) = result else {
                panic!("{} should merge: {result:?}", case.draft_id)
            };
            let source = host.write(&tree, &api::WriteOptions::default()).unwrap();
            let canonical = host
                .write(
                    &api::parse(expected.as_str(), &ParseOptions::default()).unwrap(),
                    &api::WriteOptions::default(),
                )
                .unwrap();
            assert_eq!(source, canonical, "{}", case.draft_id);
        }
    }
}

#[test]
fn staged_source_creation_cases_with_inputs() {
    for case in cases()
        .cases
        .iter()
        .filter(|case| case.kind == "createSourcePatch")
    {
        let (Some(source), Some(target_source)) = (&case.source, &case.target_source) else {
            continue;
        };
        let snapshot =
            api::SourceSnapshot::parse(source.as_bytes(), &ParseOptions::default()).unwrap();
        let target = api::parse(target_source.as_str(), &ParseOptions::default()).unwrap();
        let result =
            api::create_source_patch(&snapshot, &target, &api::TreeReadOptions::default()).unwrap();
        let SourcePatchResult::Ready { patch, .. } = result else {
            panic!("{}: {result:?}", case.draft_id)
        };
        if let Some(count) = case.expected_edit_count {
            assert_eq!(patch.edits.len(), count, "{}", case.draft_id);
        }
        let applied = api::apply_source_patch(source.as_bytes(), &patch).unwrap();
        assert_eq!(applied, target_source.as_bytes(), "{}", case.draft_id);
    }
}

#[test]
fn staged_apply_cases_with_text_inputs() {
    for case in cases()
        .cases
        .iter()
        .filter(|case| case.kind == "applySourcePatch")
    {
        let Some(source) = &case.source else { continue };
        let patch = api::SourcePatch {
            version: case.version.unwrap_or(2),
            source_fingerprint: case.source_fingerprint.clone().unwrap(),
            source_bytes: case.source_bytes.unwrap(),
            target_tree_fingerprint: format!("sha256:{}", "0".repeat(64)),
            edits: case.edits.clone().unwrap(),
        };
        let result = api::apply_source_patch(source, &patch);
        if let Some(error) = &case.expected_error {
            assert_eq!(
                result.unwrap_err().path(),
                Some(error.path.as_str()),
                "{}",
                case.draft_id
            );
        } else if let Some(expected) = &case.expected_source {
            assert_eq!(result.unwrap(), *expected, "{}", case.draft_id);
        }
    }
}

#[test]
fn staged_format_cases_with_inputs() {
    for case in cases()
        .cases
        .iter()
        .filter(|case| case.kind == "formatSourcePatch")
    {
        let Some(source) = &case.source else { continue };
        let flags = case.options.as_ref();
        let mut options = api::FormatOptions::default();
        options.align_tables = flags.and_then(|flags| flags.align_tables).unwrap_or(false);
        options.normalize = flags.and_then(|flags| flags.normalize).unwrap_or(false);
        let result = api::format_source_patch(source.as_bytes(), &options).unwrap();
        let SourcePatchResult::Ready { patch, .. } = result else {
            panic!("{}: {result:?}", case.draft_id)
        };
        if let Some(count) = case.expected_edit_count {
            assert_eq!(patch.edits.len(), count, "{}", case.draft_id);
        }
        let applied = api::apply_source_patch(source, &patch).unwrap();
        let expected = case.expected_source.clone().unwrap_or_else(|| {
            api::Carve::default()
                .format(source.as_str(), &options)
                .unwrap()
        });
        assert_eq!(applied, expected, "{}", case.draft_id);
    }
}

#[test]
fn staged_merge_cli_cases_with_arguments() {
    for case in cases()
        .cases
        .iter()
        .filter(|case| case.kind == "carve merge")
    {
        let Some(args) = &case.args else { continue };
        let dir = std::env::temp_dir().join(format!(
            "carve-merge-case-{}-{}",
            std::process::id(),
            case.draft_id
        ));
        std::fs::create_dir_all(&dir).unwrap();
        if let Some(files) = &case.files {
            for (name, source) in files {
                std::fs::write(dir.join(name), source).unwrap();
            }
        }
        let output = Command::new(env!("CARGO_BIN_EXE_carve"))
            .args(args)
            .current_dir(&dir)
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            case.expected_status,
            "{}",
            case.draft_id
        );
        if let Some(expected) = &case.expected_stdout {
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                *expected,
                "{}",
                case.draft_id
            );
        }
        check_kept_layout(case, &output);
        if let Some(category) = &case.expected_stderr_category {
            assert!(
                String::from_utf8_lossy(&output.stderr).starts_with(&format!("carve[{category}]:")),
                "{}: {:?}",
                case.draft_id,
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}

/// The `--keep-layout` fields of C2-T-065: stderr, the bytes no island
/// reaches, and readback to the merged tree (compared as canonical writes).
fn check_kept_layout(case: &Case, output: &std::process::Output) {
    let stdout = String::from_utf8_lossy(&output.stdout);
    if let Some(expected) = &case.expected_stderr {
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            *expected,
            "{}",
            case.draft_id
        );
    }
    if let Some(prefix) = &case.expected_stdout_prefix {
        assert!(
            stdout.starts_with(prefix.as_str()),
            "{}: {stdout:?}",
            case.draft_id
        );
    }
    if let Some(expected) = &case.expected_readback_source {
        let host = api::Carve::default();
        let write = |source: &str| {
            let tree = api::parse(source, &ParseOptions::default()).unwrap();
            host.write(&tree, &api::WriteOptions::default()).unwrap()
        };
        assert_eq!(write(&stdout), write(expected), "{}", case.draft_id);
    }
}

fn merge_files(name: &str, files: &[(&str, &str)], args: &[&str]) -> std::process::Output {
    let dir = std::env::temp_dir().join(format!("carve-keep-layout-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (file, source) in files {
        std::fs::write(dir.join(file), source).unwrap();
    }
    Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(args)
        .current_dir(&dir)
        .output()
        .unwrap()
}

/// C2-T-065 `--keep-layout` (carve#7676): OURS byte for byte when the merge
/// leaves its tree alone, and the canonical output with one stderr line when
/// no source patch exists.
#[test]
fn keep_layout_keeps_ours_and_falls_back_with_one_line() {
    let ours = "|= A |\n|  x  |\n\nb\r\n";
    let kept = merge_files(
        "same",
        &[("b.crv", "|= A |\n|  x  |\n\na\n"), ("o.crv", ours)],
        &["merge", "--keep-layout", "b.crv", "o.crv", "b.crv"],
    );
    assert_eq!(kept.status.code(), Some(0));
    assert_eq!(kept.stdout, ours.as_bytes());
    assert_eq!(String::from_utf8_lossy(&kept.stderr), "");
    let files = [
        ("h.crv", "# H\n\n> q\n\na\n"),
        ("t.crv", "---\n\n> q\n\na\n"),
    ];
    let plain = merge_files("plain", &files, &["merge", "h.crv", "h.crv", "t.crv"]);
    let fallback = merge_files(
        "fallback",
        &files,
        &["merge", "--keep-layout", "h.crv", "h.crv", "t.crv"],
    );
    assert_eq!(fallback.status.code(), Some(0));
    assert_eq!(fallback.stdout, plain.stdout);
    let stderr = String::from_utf8_lossy(&fallback.stderr);
    assert!(
        stderr.starts_with("carve: merge --keep-layout wrote canonical output"),
        "{stderr}"
    );
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
}
