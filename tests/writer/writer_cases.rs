//! The Carve writer (`writer.md`) against the shared corpus, through
//! `carve::api`: the `write` and `format` clause cases, the `write` examples,
//! the writer trees and the gates C2-W-002 and C2-W-003 on the render examples.
//! A case this engine cannot pass is held below with its reason; a held case
//! that passes, or that its runner never sees, fails the run (`support/holds.rs`).
use crate::holds;
use crate::written_source::{conforms, is_loss, reports_exactly, strip};

use carve::api::{
    self, Carve, EncodeOptions, Entry, Error, FormatOptions, ParseOptions, WriteOptions,
    WriteResult,
};
use holds::{Gate, Holds};
use serde_json::Value;

const LIST: &str = "carve#8935: the record at this pin lacks `/extensions`";

/// `(entry id, reason)` of the `write` and `format` clause cases.
const HELD: Holds = &[
    ("CC-9367", "carve-rs#6263: a leading blank of a cell stays"),
    (
        "CC-9390",
        "carve#8736: the comment in a span beside a lost code boundary",
    ),
    ("CC-9391", "carve-rs#6263: a lost mention is reported twice"),
    (
        "CC-9392",
        "carve#8736: the comment in the emphasis of a caption",
    ),
    (
        "CC-9433",
        "carve#8736: a lost soft break with attributes is reported twice",
    ),
    (
        "CC-9502",
        "carve#8736: a lost soft break at the start of a paragraph leaves a blank line",
    ),
    (
        "CC-9503",
        "carve#8736: the same with attributes on the paragraph",
    ),
    (
        "CC-9539",
        "carve#8736: an empty text between two soft breaks has no report",
    ),
    // carve#8935: the pinned spec states these records without the list of C2-W-167. The next pin corrects them.
    ("CC-8368", LIST),
    ("CC-8376", LIST),
    ("CC-8419", LIST),
    ("CC-8561", LIST),
    ("CC-8562", LIST),
    ("CC-8563", LIST),
    ("CC-8566", LIST),
    ("CC-8568", LIST),
    ("CC-8604", LIST),
    ("CC-8638", LIST),
    ("CC-8639", LIST),
    ("CC-8656", LIST),
    ("CC-8659", LIST),
    ("CC-8700", LIST),
    ("CC-8701", LIST),
    ("CC-8725", LIST),
    ("CC-8726", LIST),
    ("CC-8727", LIST),
    ("CC-8780", LIST),
    ("CC-8782", LIST),
    ("CC-8854", LIST),
    ("CC-8856", LIST),
    ("CC-9275", LIST),
    ("CC-9292", LIST),
    ("CC-9320", LIST),
    ("CC-9321", LIST),
    ("CC-9322", LIST),
    ("CC-9323", LIST),
    ("CC-9324", LIST),
    ("CC-9325", LIST),
    ("CC-9326", LIST),
    ("CC-9331", LIST),
    ("CC-9339", LIST),
    ("CC-9342", LIST),
    ("CC-9437", LIST),
];

/// `(example id, reason)` of the `write` examples.
const EXAMPLES_HELD: Holds = &[];

/// `(tree id, reason)` of the writer trees.
const TREES_HELD: Holds = &[];

/// `(example id, reason)` of the C2-W-002 and C2-W-003 gates on the render examples.
const ROUND_TRIP_HELD: Holds = &[];

fn load(path: &str) -> Value {
    let path = format!("{}/{path}", env!("CARGO_MANIFEST_DIR"));
    deep(&std::fs::read_to_string(path).unwrap_or_default())
}

fn deep(text: &str) -> Value {
    let mut de = serde_json::Deserializer::from_str(text);
    de.disable_recursion_limit();
    serde::Deserialize::deserialize(&mut de).unwrap_or(Value::Null)
}

fn options(v: &Value) -> WriteOptions {
    let mut o = {
        let mut value = WriteOptions::default();
        value.align_tables = v["alignTables"] == true;
        value
    };
    o.extensions = v["extensions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|name| name.parse().expect("writer extension"))
        .collect();
    o
}

fn format_options(v: &Value) -> FormatOptions {
    let write = options(v);
    let mut format = carve::api::FormatOptions::default();
    format.align_tables = write.align_tables;
    format.normalize = v["normalize"] == true;
    format.extensions = write.extensions;
    format
}

fn entry_agrees(want: &Value, got: &Entry) -> bool {
    let code = want.as_str().or_else(|| want["code"].as_str());
    code == Some(got.code.as_str())
        && want["channel"]
            .as_str()
            .is_none_or(|v| v == got.channel.as_str())
        && want["severity"]
            .as_str()
            .is_none_or(|v| v == got.severity.as_str())
        && want["path"]
            .as_str()
            .is_none_or(|v| Some(v) == got.path.as_deref())
}

/// The record checks of `expected` on `got`.
fn record(expected: &Value, got: &[Entry], out: &mut Vec<String>) {
    for d in expected["diagnostics"].as_array().into_iter().flatten() {
        if !got.iter().any(|g| entry_agrees(d, g)) {
            out.push(format!("missing {d}; reported {:?}", codes(got)));
        }
    }
    for code in expected["notReported"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if got.iter().any(|g| g.code == code) {
            out.push(format!("unexpected {code}; reported {:?}", codes(got)));
        }
    }
    if expected["diagnosticsComplete"] == true {
        let wanted = expected["diagnostics"].as_array().map_or(0, Vec::len);
        if got.len() != wanted {
            out.push(format!(
                "expected {wanted} entries; reported {:?}",
                codes(got)
            ));
        }
    }
    if expected["diagnosticsOrdered"] == true {
        let wanted = expected["diagnostics"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        if wanted.len() != got.len() || !wanted.iter().zip(got).all(|(d, g)| entry_agrees(d, g)) {
            out.push(format!("entries out of order; reported {:?}", codes(got)));
        }
    }
}

fn codes(got: &[Entry]) -> Vec<String> {
    got.iter()
        .map(|e| format!("{} {}", e.code, e.path.as_deref().unwrap_or("")))
        .collect()
}

fn refusal(expected: &Value, result: &Result<String, Error>, out: &mut Vec<String>) {
    let want = &expected["refusal"];
    let ok = match (want["error"].as_str(), result) {
        (Some("CarveWriteError"), Err(Error::Write { .. })) => true,
        (Some("CarveLayoutError"), Err(e @ Error::Layout { .. })) => {
            want["path"].as_str() == e.path() && want["reason"].as_str() == e.reason()
        }
        (Some("CarveOptionError"), Err(Error::Option { option, .. })) => want["path"]
            .as_str()
            .is_none_or(|p| p.trim_start_matches('/') == option),
        _ => false,
    };
    if !ok {
        out.push(format!("expected refusal {want}; got {result:?}"));
    }
}

fn boundary_refusal(case: &Value, input: &str, out: &mut Vec<String>) {
    let request =
        serde_json::json!({"call": "format", "source": input, "options": case["options"]});
    let reply: Value =
        serde_json::from_str(&api::json::call(&request.to_string())).unwrap_or_default();
    let want = &case["expected"]["refusal"];
    let path = want["path"].as_str().unwrap_or("").trim_start_matches('/');
    if reply["error"]["name"] != want["error"]
        || !reply["error"]["message"]
            .as_str()
            .is_some_and(|m| m.contains(path))
    {
        out.push(format!("expected refusal {want}; got {reply}"));
    }
}

fn written(
    expected: &Value,
    result: &Result<WriteResult, Error>,
    options: &Value,
    out: &mut Vec<String>,
) {
    match result {
        Ok(w) => {
            let stated: Vec<&Value> = expected["diagnostics"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|want| is_loss(want.as_str().or(want["code"].as_str()).unwrap_or("")))
                .collect();
            let losses: Vec<&Entry> = w
                .diagnostics
                .iter()
                .filter(|entry| is_loss(entry.code.as_str()))
                .collect();
            let same_losses = reports_exactly(&losses, &stated, |a, b| entry_agrees(a, b));
            if let Some(carve) = expected["carve"].as_str()
                && !conforms(carve, &w.source, same_losses, &format_options(options))
            {
                out.push(format!("--- expected\n{carve}--- got\n{}", w.source));
            }
            record(expected, &w.diagnostics, out);
        }
        Err(e) => out.push(format!("refused: {e}")),
    }
}

/// The tree of `src` as compared by C2-A-161: no positions, no source length.
fn bare_tree(src: &str) -> Value {
    let tree = api::parse(src, &ParseOptions::default()).unwrap_or_else(|e| panic!("{src:?}: {e}"));
    let mut v: Value = serde_json::from_str(&api::encode_tree_with(&tree, {
        let mut value = EncodeOptions::default();
        value.positions = false;
        value
    }))
    .unwrap_or_default();
    strip(&mut v);
    v
}

#[test]
fn delimited_table_body_keys_round_trip() {
    let carve = Carve::new();
    let opts = carve::api::FormatOptions::default();
    for input in [
        // C2-L-036: a table without rows stays delimited, whatever its bodies.
        "{table body-rows=0,0}\n```csv\n```\n",
        // C2-L-057: `body-header-rows` declares no `header-rows`.
        "{table body-rows=1 body-header-rows=1}\n```csv\n```\n",
        "{table x-header-rows=0}\n```csv\na\nb\n```\n",
        "{table header-rows=x}\n```csv\na\nb\n```\n",
        "{table header-rows=1}\n```csv\na\nb\n```\n",
        // C2-W-066, C2-B-227: bodies and a foot the attributes spell keep the delimited form.
        "{table body-rows=1,1}\n```csv\nh\na\n b\n```\n",
        "{table body-rows=1,1 body-header-rows=0,1}\n```csv\nh\n\"a\nb\"\nc\nd\n```\n",
        "{table footer-rows=1}\n```csv\nh\n a\nc\n```\n",
        // C2-B-226: an empty body after the last row leaves its lone empty cell quoted.
        "{table body-rows=0}\n```csv\n\"\"\n```\n",
    ] {
        assert_eq!(carve.format(input, &opts).unwrap(), input);
    }
    assert_eq!(
        carve
            .format("{table header-rows='1'}\n```csv\na\nb\n```\n", &opts)
            .unwrap(),
        "{table header-rows=1}\n```csv\na\nb\n```\n"
    );
}

#[test]
fn include_code_mode_writes_before_selection_and_transform_options() {
    let carve = Carve::new();
    let opts = WriteOptions::default();
    let expected = "{{ parts/plans.csv @code:csv @rows:3-4 @cols:\"Plan,Price\" }}\n";
    for input in [
        "{{ parts/plans.csv @rows:3-4 @cols:\"Plan,Price\" @code:csv }}\n",
        expected,
    ] {
        assert_eq!(
            carve
                .format(input, &carve::api::FormatOptions::default())
                .unwrap(),
            expected
        );
        let tree = api::parse(input, &ParseOptions::default()).unwrap();
        assert_eq!(carve.write(&tree, &opts).unwrap(), expected);
    }
}

#[test]
fn writer_clause_cases() {
    let carve = Carve::new();
    let cases = deep(include_str!(concat!(env!("OUT_DIR"), "/clause_cases.json")));
    let mut gate = Gate::new("write and format cases", HELD);
    for c in cases["cases"].as_array().into_iter().flatten() {
        let id = c["id"].as_str().unwrap_or("");
        let expected = &c["expected"];
        let mut opts = options(&c["options"]);
        let mut problems = Vec::new();
        match c["kind"].as_str() {
            Some("write") => {
                opts.layout = c.get("layout").map(|l| api::SourceLayout::from(l.clone()));
                let tree =
                    api::decode_tree(&c["tree"].to_string(), &api::TreeReadOptions::default());
                match tree {
                    Err(e) => problems.push(format!("tree refused: {e}")),
                    Ok(tree) => {
                        if expected.get("refusal").is_some() {
                            refusal(expected, &carve.write(&tree, &opts), &mut problems);
                            let with = carve.write_with_diagnostics(&tree, &opts);
                            if let Ok(w) = &with {
                                record(expected, &w.diagnostics, &mut problems);
                            }
                        } else {
                            written(
                                expected,
                                &carve.write_with_diagnostics(&tree, &opts),
                                &c["options"],
                                &mut problems,
                            );
                        }
                    }
                }
                gate.problems(id, &problems);
            }
            Some("format") => {
                let input = c["input"].as_str().unwrap_or("");
                if c["options"].get("headingShift").is_some()
                    || c["options"].get("profile").is_some()
                {
                    // C2-T-005: a render option has no typed format field; the JSON boundary refuses it.
                    boundary_refusal(c, input, &mut problems);
                } else if expected.get("refusal").is_some() {
                    refusal(
                        expected,
                        &carve.format(input, &format_options(&c["options"])),
                        &mut problems,
                    );
                } else {
                    written(
                        expected,
                        &carve.format_with_diagnostics(input, &format_options(&c["options"])),
                        &c["options"],
                        &mut problems,
                    );
                }
                gate.problems(id, &problems);
            }
            _ => {}
        }
    }
    gate.finish();
}

#[test]
fn writer_examples() {
    let carve = Carve::new();
    let examples = load("spec-conformance/examples.json");
    let mut gate = Gate::new("write examples", EXAMPLES_HELD);
    for e in examples["examples"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["kind"] == "write")
    {
        let id = e["id"].as_str().unwrap_or("");
        let input = e["input"].as_str().unwrap_or("");
        let mut problems = Vec::new();
        written(
            &e["expected"],
            &carve.format_with_diagnostics(input, &format_options(&e["options"])),
            &e["options"],
            &mut problems,
        );
        if let Some(carve) = e["expected"]["carve"].as_str()
            && bare_tree(carve) != bare_tree(input)
        {
            problems.push("the expected source does not read back as the input".into());
        }
        gate.problems(id, &problems);
    }
    gate.finish();
}

#[test]
fn writer_trees() {
    let carve = Carve::new();
    let trees = load("spec-trees/examples-writer.json");
    let mut gate = Gate::new("writer trees", TREES_HELD);
    for t in trees["trees"].as_array().into_iter().flatten() {
        let id = t["id"].as_str().unwrap_or("");
        let source = t["source"].as_str().unwrap_or("");
        let mut problems = Vec::new();
        match api::decode_tree(&t["tree"].to_string(), &api::TreeReadOptions::default()) {
            Err(e) => problems.push(format!("tree refused: {e}")),
            Ok(tree) => match carve.write_with_diagnostics(&tree, &WriteOptions::default()) {
                Err(e) => problems.push(format!("refused: {e}")),
                // C2-W-002: with no loss the written source reads back as the tree.
                Ok(w) if w.diagnostics.is_empty() => {
                    if bare_tree(&w.source) != bare_tree(source) {
                        problems.push(format!("write does not read back:\n{}", w.source));
                    }
                }
                Ok(w) => problems.push(format!("losses {:?}", codes(&w.diagnostics))),
            },
        }
        gate.problems(id, &problems);
    }
    gate.finish();
}

/// C2-W-002 and C2-W-003 on every render example: `parse(fmt(x)) == parse(x)`
/// and `fmt(fmt(x)) == fmt(x)` where the writer reports no loss (C2-W-131,
/// C2-W-133).
#[test]
fn format_round_trips_render_examples() {
    let carve = Carve::new();
    let examples = load("spec-conformance/examples.json");
    let mut gate = Gate::new("round-trip", ROUND_TRIP_HELD);
    let mut refused = 0;
    for e in examples["examples"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["kind"] == "render")
    {
        let id = e["id"].as_str().unwrap_or("");
        let input = e["input"].as_str().unwrap_or("");
        let mut problems = Vec::new();
        let result = carve.format_with_diagnostics(input, &carve::api::FormatOptions::default());
        let lossy = result.as_ref().is_ok_and(|w| {
            w.diagnostics.iter().any(|d| {
                matches!(
                    d.code.as_str(),
                    "structure-unspellable" | "field-unspellable" | "writer-refused"
                )
            })
        });
        match result {
            Ok(_) if lossy => refused += 1,
            Err(err) => problems.push(format!("error {err}")),
            Ok(WriteResult { source: once, .. }) => {
                if bare_tree(&once) != bare_tree(input) {
                    problems.push(format!(
                        "{input}\n--- formatted\n{once}--- reads back as another tree"
                    ));
                }
                match carve.format(once.as_str(), &carve::api::FormatOptions::default()) {
                    Ok(twice) if twice == once => {}
                    other => {
                        problems.push(format!("{input}\n--- once\n{once}--- twice\n{other:?}"));
                    }
                }
            }
        }
        gate.problems(id, &problems);
    }
    println!("round-trip: {refused} refused with a loss report");
    gate.finish();
}
