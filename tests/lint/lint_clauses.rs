//! C2-T-005: exercise every lint clause case with the pinned catalog.
use crate::holds;

use carve::diagnostic::Diagnostic;
use carve::include::{Cause, Includes, Request};
use carve::lint::{LintOptions, lint};
use carve::options::HeadingIds;
use holds::{Gate, Holds};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

fn rule_setting(state: &Value) -> carve::api::RuleSetting {
    (state.as_str().unwrap_or(""))
        .parse::<carve::api::RuleSetting>()
        .expect("on or off")
}

fn options(case: &Value) -> LintOptions {
    let mut options = LintOptions::default();
    if let Some(heading_ids) = case["options"]["headingIds"]
        .as_str()
        .and_then(|s: &str| s.parse::<HeadingIds>().ok())
    {
        options.heading_ids = heading_ids;
    }
    if let Some(rules) = case["options"]["rules"].as_object() {
        for (name, state) in rules {
            options.rules.insert(name.clone(), rule_setting(state));
        }
    }
    options.upgrade = case["options"]["upgrade"] == true;
    if let Some(platforms) = case["options"]["platforms"].as_array() {
        options.platforms = platforms
            .iter()
            .filter_map(Value::as_str)
            .map(|name| name.parse::<carve::api::Platform>().expect("platform"))
            .collect();
    }
    if let Some(extensions) = case["options"]["extensions"].as_array() {
        options.extensions = extensions
            .iter()
            .filter_map(Value::as_str)
            .map(|name| name.parse().expect("catalog extension"))
            .collect();
    }
    if let Some(files) = case.get("files") {
        let sources: HashMap<String, Vec<u8>> = files
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(name, file)| {
                file["text"]
                    .as_str()
                    .map(|text| (name.clone(), text.as_bytes().to_vec()))
            })
            .collect();
        let resolver = Arc::new(move |request: &Request<'_>| {
            (sources
                .get(request.path)
                .cloned()
                .map(|bytes| (bytes, request.path.to_string()))
                .ok_or(Cause::NotFound))
            .map(|(text, id)| carve::api::IncludeAnswer::new(text, id))
        });
        options.includes = Some(Includes::new(resolver));
    }
    options
}

fn agrees(expected: &Value, actual: &Diagnostic) -> bool {
    expected.as_str().or_else(|| expected["code"].as_str()) == Some(actual.code)
        && expected["channel"]
            .as_str()
            .is_none_or(|v| v == actual.channel)
        && expected["severity"]
            .as_str()
            .is_none_or(|v| v == actual.severity)
        && expected["file"]
            .as_str()
            .is_none_or(|v| Some(v) == actual.file.as_deref())
        && expected["path"]
            .as_str()
            .is_none_or(|v| Some(v) == actual.path.as_deref())
        && expected["line"]
            .as_u64()
            .is_none_or(|v| actual.pos.is_some_and(|pos| u64::from(pos.start_line) == v))
        && expected["column"].as_u64().is_none_or(|v| {
            actual
                .pos
                .is_some_and(|pos| u64::from(pos.start_column) == v)
        })
        && expected["endLine"]
            .as_u64()
            .is_none_or(|v| actual.pos.is_some_and(|pos| u64::from(pos.end_line) == v))
        && expected["endColumn"]
            .as_u64()
            .is_none_or(|v| actual.pos.is_some_and(|pos| u64::from(pos.end_column) == v))
        && expected["includedBy"]
            .as_array()
            .is_none_or(|chain| included_by_agrees(chain, actual))
}

// C2-T-020: the include chain of an entry with `file`, from its first reach.
fn included_by_agrees(chain: &[Value], actual: &Diagnostic) -> bool {
    chain.len() == actual.included_by.len()
        && chain.iter().zip(&actual.included_by).all(|(site, got)| {
            site["file"].as_str() == got.file.as_deref()
                && site["line"].as_u64() == Some(u64::from(got.line))
                && site["column"].as_u64() == Some(u64::from(got.column))
        })
}

/// `(case id, cause)`: rulings this engine has not ported yet.
#[rustfmt::skip]
const HELD: Holds = &[
    ("CC-9596", "carve-rs#6263: the anonymous div has no finding"),
    ("CC-9632", "carve#8986: a list behind a quote mark on the marker line"),
    ("CC-9633", "carve#8986: a list behind a quote mark on the marker line"),
    ("CC-9634", "carve#8986: a list behind a quote mark on the marker line"),
    ("CC-9635", "carve#8986: a list behind a quote mark on the marker line"),
    ("CC-9652", "carve#9024: a heading id that holds a snippet use"),
    ("CC-9665", "carve#8906: a cell that spans rows and columns"),
    ("CC-9678", "carve#8906: a cell that spans rows and columns"),
    ("CC-9701", "carve#9024: a heading id that holds a snippet use"),
    ("CC-9702", "carve#9024: a heading id that holds a snippet use"),
    ("CC-9814", "carve#8736: a duplicate id in an included file"),
];

#[test]
fn pinned_lint_clause_cases() {
    let path = concat!(env!("OUT_DIR"), "/clause_cases.json");
    let text = std::fs::read_to_string(path).unwrap();
    let mut parser = serde_json::Deserializer::from_str(&text);
    parser.disable_recursion_limit();
    let corpus: Value = serde::Deserialize::deserialize(&mut parser).unwrap();
    let mut checked = 0;
    let mut gate = Gate::new("lint clause cases", HELD);
    for case in corpus["cases"].as_array().into_iter().flatten() {
        if case["kind"] != "lint" || case["expected"].get("refusal").is_some() {
            continue;
        }
        let input = case["input"].as_str().unwrap_or("");
        let actual = lint(input, &options(case));
        let id = case["id"].as_str().unwrap_or("");
        gate.check(id, true, String::new);
        for expected in case["expected"]["diagnostics"]
            .as_array()
            .into_iter()
            .flatten()
        {
            checked += 1;
            gate.check(id, actual.iter().any(|d| agrees(expected, d)), || {
                format!("expected {expected}; actual {actual:?}")
            });
        }
        for code in case["expected"]["notReported"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            checked += 1;
            gate.check(id, !actual.iter().any(|d| d.code == code), || {
                format!("unexpected {code}; actual {actual:?}")
            });
        }
        if case["expected"]["diagnosticsComplete"] == true {
            checked += 1;
            let wanted = case["expected"]["diagnostics"]
                .as_array()
                .map_or(0, Vec::len);
            gate.check(id, actual.len() == wanted, || {
                format!("incomplete list; actual {actual:?}")
            });
        }
    }
    println!("checked {checked} lint clause expectations");
    gate.finish();
}

fn read_spec(path: &str) -> Value {
    let path = format!("{}/{path}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// C2-W-106: the spec's trigger and near miss of every live lint rule, both run with the pair's options.
#[test]
fn lint_pairs_cover_every_catalog_rule() {
    let pairs = read_spec("spec-conformance/lint-pairs.json");
    // The pinned catalog with the rows of `build/lint-model-engine.json`.
    let catalog: Value =
        serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/lint-rules.json"))).unwrap();
    let mut live: Vec<&str> = catalog["rules"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| {
            row["channel"] == "lint" && row["status"] != "void" && row["status"] != "obsolete"
        })
        .filter_map(|row| row["id"].as_str())
        .collect();
    let pairs = pairs["pairs"].as_array().expect("lint pairs");
    let mut covered: Vec<&str> = pairs
        .iter()
        .filter_map(|pair| pair["rule"].as_str())
        .collect();
    live.sort_unstable();
    covered.sort_unstable();
    assert_eq!(covered, live);
    let mut failures = Vec::new();
    for pair in pairs {
        let rule = pair["rule"].as_str().unwrap_or("");
        let run = |side: &Value| {
            let mut case = serde_json::json!({ "options": pair["options"] });
            if let Some(files) = side.get("files") {
                case["files"] = files.clone();
            }
            lint(side["input"].as_str().unwrap_or(""), &options(&case))
        };
        let yes = run(&pair["trigger"]);
        for expected in pair["trigger"]["findings"].as_array().into_iter().flatten() {
            match yes.iter().find(|d| agrees(expected, d)) {
                Some(found)
                    if found.pos.is_some()
                        && !found.message.is_empty()
                        && !found.message.contains("${") => {}
                _ => failures.push(format!("{rule}: expected {expected}; actual {yes:?}")),
            }
        }
        let no = run(&pair["nearMiss"]);
        if no.iter().any(|d| d.code == rule) {
            failures.push(format!("{rule}: near miss reports; actual {no:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
