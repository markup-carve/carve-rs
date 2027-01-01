//! Every `cli` clause case of `spec-conformance/` through the
//! binary. `conformance.rs` leaves the `cli` kind to other gates, which ran only
//! the extension and `headingShift` cases, so Djot import cases such as CC-2698
//! and CC-2711 failed unseen (carve-rs#5304, carve-rs#5305).
use crate::cli_stdin::WriteStdin;
use crate::common;

use common::parse_json;
use serde_json::Value;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// `(case id, cause)` of cases this engine does not pass yet; a held case that passes fails the run.
const HELD: &[(&str, &str)] = &[
    ("CC-9653", "carve#9003: a report over a file the run reads"),
    ("CC-9654", "carve#9003: a report over a file the run reads"),
    ("CC-9658", "carve#9003: a report over a file the run reads"),
    ("CC-9700", "carve#9003: a report over a file the run reads"),
    ("CC-9706", "carve#8933: text beside the code of a pre"),
    ("CC-9707", "carve#8933: text beside the code of a pre"),
    (
        "CC-9819",
        "carve#9042: a definition of a file included in a container",
    ),
    (
        "CC-9820",
        "carve#9042: a definition of a file included in a container",
    ),
    (
        "CC-9821",
        "carve#9042: a definition of a file included in a container",
    ),
    (
        "CC-9823",
        "carve#9042: a definition of a file included in a container",
    ),
    (
        "CC-9824",
        "carve#9042: a definition of a file included in a container",
    ),
    (
        "CC-9825",
        "carve#9042: a definition of a file included in a container",
    ),
];

fn dir(id: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("carve-rs-cli-cases-{}-{id}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn bytes(hex: &str) -> Vec<u8> {
    hex.split_whitespace()
        .map(|b| u8::from_str_radix(b, 16).unwrap())
        .collect()
}

fn run_case(case: &Value) -> Option<String> {
    let id = case["id"].as_str().unwrap();
    let dir = dir(id);
    for (name, file) in case["files"].as_object().into_iter().flatten() {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let content = match file["bytes"].as_str() {
            Some(hex) => bytes(hex),
            None => file["text"].as_str().unwrap().as_bytes().to_vec(),
        };
        std::fs::write(path, content).unwrap();
    }
    let args: Vec<&str> = case["args"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(&args)
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdin = case["stdin"].as_str().unwrap_or("").to_owned();
    let mut pipe = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || {
        pipe.write_all_or_broken_pipe(stdin.as_bytes()).unwrap();
    });
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap();
    let want = &case["expected"];
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let mut problems = Vec::new();
    if let Some(status) = want["status"].as_i64()
        && out.status.code().map(i64::from) != Some(status)
    {
        problems.push(format!("status {:?}: {stderr}", out.status.code()));
    }
    if let Some(text) = want["stdout"].as_str()
        && stdout != text
    {
        problems.push(format!("stdout\n{stdout}\nwant\n{text}"));
    }
    if let Some(json) = want.get("stdoutJson")
        && serde_json::from_str::<Value>(&stdout).ok().as_ref() != Some(json)
    {
        problems.push(format!("stdoutJson\n{stdout}\nwant\n{json}"));
    }
    // C2-T-039: `null` means no failure line opens standard error; a case without the field leaves it open.
    match want.get("stderrCategory").map(Value::as_str) {
        Some(Some(category)) if !stderr.starts_with(&format!("carve[{category}]:")) => {
            problems.push(format!("stderr {stderr}"));
        }
        Some(None) if stderr.starts_with("carve[") => problems.push(format!("stderr {stderr}")),
        _ => {}
    }
    for (key, text) in [
        ("stdoutDiagnostics", &stdout),
        ("stderrDiagnostics", &stderr),
    ] {
        if let Some(lines) = want[key].as_array()
            && !diagnostics_agree(lines, text)
        {
            problems.push(format!("{key}\n{text}\nwant\n{}", want[key]));
        }
    }
    for (name, file) in want["filesAfter"].as_object().into_iter().flatten() {
        let actual = std::fs::read_to_string(dir.join(name)).ok();
        let agrees = if file.is_null() {
            actual.is_none()
        } else if let Some(json) = file.get("json") {
            actual
                .and_then(|a| serde_json::from_str::<Value>(&a).ok())
                .as_ref()
                == Some(json)
        } else {
            actual.as_deref() == file["text"].as_str()
        };
        if !agrees {
            problems.push(format!("filesAfter {name}"));
        }
    }
    (!problems.is_empty()).then(|| problems.join("\n"))
}

/// C2-T-019: `FILE:LINE:COLUMN: SEVERITY CODE MESSAGE` or `FILE: SEVERITY CODE MESSAGE`.
fn diagnostic(line: &str) -> Option<Value> {
    let (head, rest) = line.split_once(": ")?;
    let mut parts = rest.splitn(3, ' ');
    let severity = parts.next()?;
    let code = parts.next()?;
    if !matches!(severity, "error" | "warning" | "info" | "hint") {
        return None;
    }
    let mut fields = head.rsplitn(3, ':');
    // C2-T-019: an entry with `includedBy` ends its line with ` (included from SITES)`.
    let included_from = line
        .strip_suffix(')')
        .and_then(|l| l.rsplit_once(" (included from "))
        .map_or(Value::Null, |(_, sites)| sites.into());
    let mut d =
        serde_json::json!({"severity": severity, "code": code, "includedFrom": included_from});
    match (fields.next(), fields.next(), fields.next()) {
        (Some(column), Some(line), Some(file)) if column.parse::<u64>().is_ok() => {
            d["file"] = file.into();
            d["line"] = line.parse::<u64>().ok()?.into();
            d["column"] = column.parse::<u64>().ok()?.into();
        }
        _ => d["file"] = head.into(),
    }
    Some(d)
}

/// The message is not compared, and a field the case leaves out is not either.
fn diagnostics_agree(want: &[Value], text: &str) -> bool {
    let got: Vec<Value> = text.lines().filter_map(diagnostic).collect();
    got.len() == want.len()
        && want.iter().zip(&got).all(|(w, g)| {
            w.as_object()
                .into_iter()
                .flatten()
                .all(|(k, v)| k == "message" || g.get(k) == Some(v))
        })
}

#[test]
fn every_cli_clause_case() {
    let corpus = parse_json(include_str!(concat!(env!("OUT_DIR"), "/clause_cases.json")));
    let mut failures = Vec::new();
    let mut count = 0;
    for case in corpus["cases"].as_array().unwrap() {
        if case["kind"] != "cli" {
            continue;
        }
        count += 1;
        let id = case["id"].as_str().unwrap();
        let held = HELD.iter().any(|(h, _)| *h == id);
        match (run_case(case), held) {
            (Some(p), false) => failures.push(format!("{id}: {p}")),
            (None, true) => failures.push(format!("{id}: held but passes; drop the hold")),
            _ => {}
        }
    }
    assert!(count > 0, "no cli clause cases");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn diagnostic_lines_parse_with_and_without_a_range() {
    let text = "a.crv:1:3: warning markdown-strong-double-star Markdown text\n\
                b.crv: error include-missing No such file\n\
                carve[render-loss]: a.crv: lost\n";
    let want = serde_json::json!([
        {"file": "a.crv", "line": 1, "column": 3, "severity": "warning", "code": "markdown-strong-double-star"},
        {"file": "b.crv", "severity": "error", "code": "include-missing"},
    ]);
    assert!(diagnostics_agree(want.as_array().unwrap(), text));
    assert!(!diagnostics_agree(&want.as_array().unwrap()[..1], text));
}
