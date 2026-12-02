//! Every `cli` clause case of `spec-conformance/clause-cases.json` through the
//! binary. `conformance.rs` leaves the `cli` kind to other gates, which ran only
//! the extension and `headingShift` cases, so Djot import cases such as CC-2698
//! and CC-2711 failed unseen (carve-rs#5304, carve-rs#5305).
mod common;

use common::parse_json;
use serde_json::Value;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// `(case id, cause)` of cases this engine does not pass yet; a held case that passes fails the run.
const HELD: &[(&str, &str)] = &[];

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
        let _ = pipe.write_all(stdin.as_bytes());
    });
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap();
    let want = &case["expected"];
    let stderr = String::from_utf8_lossy(&out.stderr);
    if let Some(status) = want["status"].as_i64()
        && out.status.code().map(i64::from) != Some(status)
    {
        return Some(format!("status {:?}: {stderr}", out.status.code()));
    }
    if let Some(text) = want["stdout"].as_str() {
        let got = String::from_utf8_lossy(&out.stdout);
        if got != text {
            return Some(format!("stdout\n{got}\nwant\n{text}"));
        }
    }
    if let Some(category) = want["stderrCategory"].as_str()
        && !stderr.starts_with(&format!("carve[{category}]:"))
    {
        return Some(format!("stderr {stderr}"));
    }
    None
}

#[test]
fn every_cli_clause_case() {
    let corpus = parse_json(include_str!("../spec-conformance/clause-cases.json"));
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
