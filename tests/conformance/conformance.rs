//! The shared conformance corpus of the specification (`spec-conformance/`, a
//! copy of `spec/0.2/conformance/` at `spec-data/SOURCE_COMMIT`) as the gate of
//! this engine. Every entry of a kind the engine implements passes, or is held
//! below with the clause that shows the corpus wrong; a held entry must keep
//! failing and be a case of its runner (`support/holds.rs`).
use crate::common;
use crate::holds;

use carve::include::{Cause, Includes, Request};
use carve::options::{HeadingIds, Profile, RenderOptions, SoftBreak, UrlPolicy};
use common::{parse_json, sorted};
use holds::Gate;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

/// C2-T-005: `(entry id, checked field)` of `c2_conformance_clause_cases` held outside the
/// core stage.
const CLAUSE_HELD: &[(&str, &str)] = &[
    // C2-H-206, C2-H-207: `codeBlockRenderer` is a host function this engine does not take yet.
    ("CC-1272", "html"),
    ("CC-1274", "html"),
    ("CC-1275", "html"),
    ("CC-1276", "html"),
    ("CC-1277", "html"),
    ("CC-1278", "html"),
    ("CC-1279", "html"),
    ("CC-1283", "html"),
    ("CC-1284", "html"),
    ("CC-1286", "html"),
    ("CC-2228", "html"),
    // carve#8723, carve#8743: images behind notes and delimiters that stay open.
    ("CC-9087", "html"),
    ("CC-9088", "html"),
    ("CC-9089", "html"),
    // carve#9024: a heading id that holds a snippet use.
    ("CC-9650", "html"),
    ("CC-9651", "html"),
    // carve#8989: a quoted value that starts with punctuation.
    ("CC-9655", "html"),
    ("CC-9655", "children"),
    // carve#8906: a cell that spans rows and columns.
    ("CC-9660", "html"),
    ("CC-9660", "children"),
    ("CC-9669", "html"),
    ("CC-9669", "children"),
    ("CC-9670", "html"),
    ("CC-9670", "children"),
    ("CC-9671", "html"),
    ("CC-9671", "children"),
    ("CC-9672", "html"),
    ("CC-9672", "children"),
    ("CC-9673", "html"),
    ("CC-9673", "children"),
    ("CC-9677", "html"),
    ("CC-9677", "children"),
    // carve#9010: an include section outside ASCII.
    ("CC-9684", "html"),
    ("CC-9685", "html"),
    ("CC-9686", "html"),
    ("CC-9687", "children"),
];

/// `(entry id, checked field)` of `c2_t_005_parse_and_render_clause_diagnostics` held.
const DIAGNOSTICS_HELD: &[(&str, &str)] = &[
    // carve#9010: an include section outside ASCII.
    ("CC-9690", "diagnostic:include-section"),
];

/// `(entry id, checked field)` of `c2_conformance_examples` held.
const EXAMPLES_HELD: &[(&str, &str)] = &[];

/// `(entry id, checked field)` of `c2_t_005_tree_clause_cases` held.
const TREE_CASES_HELD: &[(&str, &str)] = &[
    // carve#8906: a cell that spans rows and columns.
    ("CC-9683", "refusal"),
];

/// `(entry id, checked field)` of `c2_t_005_core_render_refusals` held.
const REFUSALS_HELD: &[(&str, &str)] = &[];

/// `(tree id, checked field)` of `c2_a_tree_gate_fixtures` held.
const TREES_HELD: &[(&str, &str)] = &[];

/// A case with extensions or a host runs through the JSON boundary in
/// `api_standard.rs`, and a case with fixed renderer output (C2-X-083) through
/// `renderer_output_7839.rs`, not through the core calls of this gate.
fn through_host(c: &Value) -> bool {
    c.get("host").is_some()
        || c["options"].get("extensions").is_some()
        || crate::renderer_output_7839::has_fixed_output(c)
}

/// C2-T-005: operations outside this core gate.
const LATER: &[&str] = &[
    "write", "import", "lint", "format", "layout", "migrate", "cli", "patch", "view",
];

fn load(name: &str) -> Value {
    let path = format!("{}/spec-conformance/{name}", env!("CARGO_MANIFEST_DIR"));
    parse_json(&std::fs::read_to_string(path).unwrap_or_default())
}

fn lint_channel() -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/spec-data/lint-rules.json"
    ))
    .unwrap_or_default();
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    v["rules"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let id = r["id"].as_str().unwrap_or("").to_string();
            (id, r["channel"].as_str().unwrap_or("").to_string())
        })
        .collect()
}

fn set_labels(labels: &mut carve::api::Labels, v: &Value) {
    for (key, value) in v.as_object().into_iter().flatten() {
        if let Some(text) = value.as_str() {
            labels.set(key, text).expect("label key");
        }
    }
}

/// The options of an entry, by the names of `data/options.json`.
#[must_use]
pub fn options(v: &Value, files: Option<&Value>) -> RenderOptions {
    let mut o = RenderOptions::default();
    set_labels(&mut o.labels, &v["labels"]);
    o.xref_display = v["xrefDisplay"].as_bool().unwrap_or(false);
    if let Some(h) = v["headingIds"]
        .as_str()
        .and_then(|s: &str| s.parse::<HeadingIds>().ok())
    {
        o.heading_ids = h;
    }
    if let Some(p) = v["profile"]
        .as_str()
        .and_then(|s: &str| s.parse::<Profile>().ok())
    {
        o.profile = p;
    }
    if let Some(s) = v["softBreak"]
        .as_str()
        .and_then(|s: &str| s.parse::<SoftBreak>().ok())
    {
        o.soft_break = s;
    }
    if let Some(codes) = v["allowLosses"].as_array() {
        o.allow_losses = codes
            .iter()
            // A code outside the catalog has no typed form; its refusal cases run through JSON.
            .filter_map(|c| {
                c.as_str()
                    .and_then(carve::api::DiagnosticCode::from_catalog)
            })
            .collect();
    }
    if let Some(n) = v["maxLosses"].as_u64() {
        o.max_losses = usize::try_from(n).unwrap_or(usize::MAX);
    }
    if let Some(n) = v["headingShift"].as_u64() {
        o.heading_shift = u8::try_from(n).unwrap_or(u8::MAX);
    }
    for (key, slot) in [
        ("sourceLines", &mut o.source_lines),
        ("roundtrip", &mut o.roundtrip),
        ("rawHtml", &mut o.raw_html),
        ("sections", &mut o.sections),
        ("smartTypography", &mut o.smart_typography),
        ("strictLosses", &mut o.strict_losses),
    ] {
        if let Some(b) = v[key].as_bool() {
            *slot = b;
        }
    }
    if let Some(s) = v["social"].as_object() {
        let url = |k: &str| s.get(k).and_then(Value::as_str).map(str::to_owned);
        o.social = Some({
            let mut value = carve::options::Social::default();
            value.mention_url = url("mentionUrl");
            value.tag_url = url("tagUrl");
            value
        });
    }
    let list = |k: &str| {
        v["urlPolicy"][k].as_array().map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_owned))
                .collect::<Vec<_>>()
        })
    };
    if let Some(a) = list("allow") {
        o.url_policy = UrlPolicy::Allow(a);
    } else if let Some(d) = list("deny") {
        o.url_policy = UrlPolicy::Deny(d);
    }
    if let Some(files) = files {
        let mut inc = Includes::new(serving(files));
        if let Some(d) = v["includes"]["depth"].as_u64() {
            inc.depth = usize::try_from(d).unwrap_or(0);
        }
        if let Some(b) = v["includes"]["bytes"].as_u64() {
            inc.bytes = usize::try_from(b).unwrap_or(0);
        }
        inc.file = v["includes"]["file"].as_str().map(str::to_string);
        o.includes = Some(inc);
    }
    o
}

/// includes.md, conventions: a resolver that serves exactly `files`, each
/// under its name, which is also its id.
#[must_use]
pub fn serving(files: &Value) -> carve::include::Resolver {
    let mut map: BTreeMap<String, Result<Vec<u8>, Cause>> = BTreeMap::new();
    for (name, f) in files.as_object().into_iter().flatten() {
        let cause = match f["error"].as_str() {
            Some("outside-root") => Some(Cause::OutsideRoot),
            Some("unreadable") => Some(Cause::Unreadable),
            Some("non-text") => Some(Cause::NonText),
            Some("not-found") => Some(Cause::NotFound),
            _ => None,
        };
        if let Some(cause) = cause {
            map.insert(name.clone(), Err(cause));
            continue;
        }
        let bytes = if let Some(t) = f["text"].as_str() {
            t.as_bytes().to_vec()
        } else {
            let hex = f["bytes"].as_str().unwrap_or("").replace(' ', "");
            (0..hex.len() / 2)
                .filter_map(|i| u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok())
                .collect()
        };
        map.insert(name.clone(), Ok(bytes));
    }
    Arc::new(move |r: &Request<'_>| {
        (map.get(r.path)
            .map(|b| {
                b.as_ref()
                    .map(|bytes| (bytes.clone(), r.path.to_string()))
                    .map_err(|e| *e)
            })
            .ok_or(Cause::NotFound)
            .and_then(std::convert::identity))
        .map(|(text, id)| carve::api::IncludeAnswer::new(text, id))
    })
}

fn without_pos(v: &mut Value) {
    match v {
        Value::Object(m) => {
            m.remove("pos");
            m.remove("segments");
            m.values_mut().for_each(without_pos);
        }
        Value::Array(a) => a.iter_mut().for_each(without_pos),
        _ => {}
    }
}

fn without_include_payload(v: &mut Value) {
    match v {
        Value::Object(m) => {
            if m.get("type") == Some(&Value::String("include".into())) {
                m.remove("children");
                m.remove("file");
            }
            m.values_mut().for_each(without_include_payload);
        }
        Value::Array(a) => a.iter_mut().for_each(without_include_payload),
        _ => {}
    }
}

/// `pos` and `segments` are skipped on each node whose expected value holds no `pos`
/// (conformance README, "Comparing").
fn without_unstated_pos(want: &Value, got: &mut Value) {
    match (want, got) {
        (Value::Object(w), Value::Object(g)) => {
            if !w.contains_key("pos") {
                g.remove("pos");
                g.remove("segments");
            }
            for (k, v) in g.iter_mut() {
                match w.get(k) {
                    Some(wv) => without_unstated_pos(wv, v),
                    None => without_pos(v),
                }
            }
        }
        (Value::Array(w), Value::Array(g)) => {
            for (i, v) in g.iter_mut().enumerate() {
                match w.get(i) {
                    Some(wv) => without_unstated_pos(wv, v),
                    None => without_pos(v),
                }
            }
        }
        _ => {}
    }
}

/// One runner of this gate; `CORPUS_FAILURES` names a directory for its failure list.
struct Run(Gate);

impl Run {
    fn check(&mut self, id: &str, field: &str, ok: bool, detail: impl FnOnce() -> String) {
        self.0.check_field(id, field, ok, detail);
    }

    fn finish(self, name: &str) {
        let judged = self.0.judge();
        if let Ok(dir) = std::env::var("CORPUS_FAILURES") {
            let _ = std::fs::write(format!("{dir}/{name}.txt"), judged.lines().join("\n"));
        }
        judged.assert();
    }
}

fn run(name: &str, holds: &[(&str, &str)]) -> Run {
    Run(Gate::by_field(name, holds))
}

fn diagnostics(run: &mut Run, id: &str, want: &Value, got: &[String]) {
    for code in want
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        run.check(
            id,
            &format!("diagnostics:{code}"),
            got.iter().any(|g| g == code),
            || format!("missing {code}; reported {got:?}"),
        );
    }
}

#[test]
fn c2_conformance_examples() {
    let corpus = load("examples.json");
    let mut run = run("examples", EXAMPLES_HELD);
    let mut later = 0;
    for e in corpus["examples"].as_array().into_iter().flatten() {
        let id = e["id"].as_str().unwrap_or("");
        let kind = e["kind"].as_str().unwrap_or("");
        if LATER.contains(&kind) {
            later += 1;
            continue;
        }
        let files = (kind == "include").then(|| &e["files"]);
        let opts = options(&e["options"], files);
        let input = e["input"].as_str().unwrap_or("");
        let out = carve::render_with_diagnostics(input, &opts);
        let expected = &e["expected"];
        if let Some(html) = expected["html"].as_str() {
            run.check(id, "html", out.html == html, || {
                format!("{input}\n--- expected\n{html}\n--- got\n{}", out.html)
            });
        }
        if let Some(piece) = expected["htmlIncludes"].as_str() {
            run.check(id, "htmlIncludes", out.html.contains(piece), || {
                format!(
                    "{input}\n--- expected a piece\n{piece}\n--- got\n{}",
                    out.html
                )
            });
        }
        if let Some(tree) = expected.get("tree") {
            let got = parse_json(&carve::tree_json(input, &opts));
            let (want, got) = (sorted(tree), sorted(&got));
            run.check(id, "tree", want == got, || {
                format!("{input}\n--- expected\n{want}\n--- got\n{got}")
            });
        }
        if let Some(d) = expected.get("diagnostics") {
            let mut got = out.codes();
            let channels = lint_channel();
            if d.as_array().is_some_and(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .any(|code| channels.get(code).map(String::as_str) == Some("lint"))
            }) {
                got.extend(
                    carve::lint::lint(input, &carve::lint::LintOptions::default())
                        .into_iter()
                        .map(|finding| finding.code.to_string()),
                );
            }
            diagnostics(&mut run, id, d, &got);
        }
    }
    println!("later stage (write, import): {later}");
    run.finish("examples");
}

#[test]
fn c2_conformance_clause_cases() {
    let corpus = parse_json(include_str!(concat!(env!("OUT_DIR"), "/clause_cases.json")));
    let mut run = run("clause-cases", CLAUSE_HELD);
    for c in corpus["cases"].as_array().into_iter().flatten() {
        if c["kind"].as_str().is_some_and(|kind| LATER.contains(&kind)) || through_host(c) {
            continue;
        }
        let id = c["id"].as_str().unwrap_or("");
        let input = c["input"].as_str().unwrap_or("");
        let opts = options(&c["options"], c.get("files"));
        if let Some(html) = c["expected"]["html"].as_str() {
            let got = if let Some(tree) = c.get("tree") {
                let read = carve::reader::read_tree_value(tree.clone()).unwrap();
                carve::render_tree(read.document(), &opts).unwrap()
            } else {
                carve::render(input, &opts)
            };
            run.check(id, "html", got == html, || {
                format!("{input}\n--- expected\n{html}\n--- got\n{got}")
            });
        }
        if let Some(children) = c["expected"].get("children") {
            let mut got = parse_json(&carve::tree_json(input, &opts));
            let mut want = children.clone();
            without_unstated_pos(children, &mut got["children"]);
            without_include_payload(&mut got);
            without_include_payload(&mut want);
            let (want, got) = (sorted(&want), sorted(&got["children"]));
            run.check(id, "children", want == got, || {
                format!("{input}\n--- expected\n{want}\n--- got\n{got}")
            });
        }
    }
    run.finish("clause-cases");
}

#[test]
fn c2_t_054_render_view_clause_cases() {
    let corpus = parse_json(include_str!(concat!(env!("OUT_DIR"), "/clause_cases.json")));
    let mut run = run("render-view-clause-cases", &[]);
    let mut seen = 0;
    for c in corpus["cases"].as_array().into_iter().flatten() {
        if c["kind"] != "view" {
            continue;
        }
        seen += 1;
        let id = c["id"].as_str().unwrap_or("");
        let input = c["input"].as_str().unwrap_or("");
        let opts = options(&c["options"], c.get("files"));
        let limits = carve::snippet::Limits {
            depth: c["host"]["limits"]["snippetDepth"]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok()),
            nodes: c["host"]["limits"]["snippetNodes"]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok()),
            derived: c["host"]["limits"]["derivedTextBytes"]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok()),
        };
        let got = carve::snippet::with_limits(limits, || {
            carve::api::Carve::new().render_view(input, &opts).unwrap()
        });
        let got = serde_json::to_value(got).unwrap();
        let children = &c["expected"]["children"];
        let mut got_children = got["children"].clone();
        without_unstated_pos(children, &mut got_children);
        let (want, actual) = (sorted(children), sorted(&got_children));
        run.check(id, "children", want == actual, || {
            format!("{input}\n--- expected\n{want}\n--- got\n{actual}")
        });
    }
    assert_eq!(seen, 5);
    run.finish("render-view-clause-cases");
}

/// A tree case whose reader registers the extensions of `options` (C2-T-005), read by the JSON call.
fn check_registered_tree(run: &mut Run, id: &str, c: &Value) {
    let text = c["json"]
        .as_str()
        .map_or_else(|| c["tree"].to_string(), str::to_string);
    let options = json!({"extensions": c["options"]["extensions"]});
    let request = json!({"call": "decodeTree", "json": text, "options": options});
    let reply = parse_json(&carve::api::json::call(&request.to_string()));
    let got = &reply["error"];
    let ok = match c["expected"].get("refusal") {
        None => reply.get("ok").is_some(),
        Some(want) => {
            let place = got["path"].as_str().zip(want["path"].as_str());
            place.is_some_and(|(got, want)| got.starts_with(want))
                && (want["reason"].is_null() || want["reason"] == got["reason"])
        }
    };
    run.check(id, "registered", ok, || {
        format!("expected {}; got {reply}", c["expected"])
    });
}

#[test]
fn c2_t_005_tree_clause_cases() {
    let corpus = parse_json(include_str!(concat!(env!("OUT_DIR"), "/clause_cases.json")));
    let mut run = run("tree-clause-cases", TREE_CASES_HELD);
    for c in corpus["cases"].as_array().into_iter().flatten() {
        if c["kind"] != "tree" {
            continue;
        }
        let id = c["id"].as_str().unwrap_or("");
        if let Some(annotations) = c.get("annotations") {
            let input = c
                .get("json")
                .and_then(Value::as_str)
                .map_or_else(|| c["tree"].to_string(), str::to_string);
            let result = carve::api::AnnotationRanges::from_value(annotations.clone()).and_then(
                |annotations| {
                    carve::api::decode_tree(&input, &{
                        let mut value = carve::api::TreeReadOptions::default();
                        value.annotations = Some(&annotations);
                        value
                    })
                },
            );
            if let Some(want) = c["expected"].get("refusal") {
                let path = want["path"].as_str();
                let ok = matches!(&result, Err(carve::api::Error::Tree(
                    carve::reader::TreeError { path: got, .. }
                )) if path.is_none_or(|p| p == got));
                run.check(id, "refusal", ok, || {
                    format!("expected {want}; got {result:?}")
                });
            } else {
                run.check(id, "accepted", result.is_ok(), || format!("{result:?}"));
            }
            continue;
        }
        if c["options"].get("extensions").is_some() {
            check_registered_tree(&mut run, id, c);
            continue;
        }
        let result = if let Some(json) = c["json"].as_str() {
            carve::reader::read_tree_json(json)
        } else {
            carve::reader::read_tree_value(c["tree"].clone())
        };
        if let Some(want) = c["expected"].get("refusal") {
            let path = want["path"].as_str();
            let ok = match &result {
                Err(e) if e.reason == carve::api::TreeErrorReason::JsonSyntax => {
                    path.is_none_or(|p| p == e.path)
                        && want["reason"]
                            .as_str()
                            .is_none_or(|r| r == e.reason.as_str())
                }
                Err(carve::reader::TreeError { path: got, .. }) => path.is_none_or(|p| {
                    got == p
                        || got.starts_with(&format!("{p}/"))
                        || p.starts_with(&format!("{got}/"))
                }),
                Ok(_) => false,
            };
            run.check(id, "refusal", ok, || {
                format!("expected {want}; got {result:?}")
            });
        } else {
            run.check(id, "accepted", result.is_ok(), || format!("{result:?}"));
            if let (Ok(read), Some(want)) = (&result, c["expected"].get("tree")) {
                // C2-A-013: the tree of an envelope is what decodeTree returns.
                let got = match c["json"].as_str() {
                    Some(json) if parse_json(json).get("document").is_some() => parse_json(
                        &carve::api::decode_tree(json, &carve::api::TreeReadOptions::default())
                            .map_or_else(
                                |e| format!("{{\"refused\":{:?}}}", e.to_string()),
                                |t| carve::api::encode_tree(&t),
                            ),
                    ),
                    _ => parse_json(&carve::reader::write_tree_json(read)),
                };
                run.check(id, "tree", sorted(&got) == sorted(want), || {
                    format!("expected {want}; got {got}")
                });
            }
        }
    }
    run.finish("tree-clause-cases");
}

fn diagnostic_agrees(want: &Value, got: &carve::diagnostic::Diagnostic) -> bool {
    let code = want.as_str().or_else(|| want["code"].as_str());
    code == Some(got.code)
        && want["channel"].as_str().is_none_or(|v| v == got.channel)
        && want["severity"].as_str().is_none_or(|v| v == got.severity)
        && want["file"]
            .as_str()
            .is_none_or(|v| Some(v) == got.file.as_deref())
        && want["path"]
            .as_str()
            .is_none_or(|v| Some(v) == got.path.as_deref())
        && want["line"].as_u64().is_none_or(|v| {
            got.pos
                .as_ref()
                .is_some_and(|p| u64::from(p.start_line) == v)
        })
        && want["column"].as_u64().is_none_or(|v| {
            got.pos
                .as_ref()
                .is_some_and(|p| u64::from(p.start_column) == v)
        })
        && want["endLine"]
            .as_u64()
            .is_none_or(|v| got.pos.as_ref().is_some_and(|p| u64::from(p.end_line) == v))
        && want["endColumn"].as_u64().is_none_or(|v| {
            got.pos
                .as_ref()
                .is_some_and(|p| u64::from(p.end_column) == v)
        })
}

#[test]
fn c2_t_005_parse_and_render_clause_diagnostics() {
    let corpus = parse_json(include_str!(concat!(env!("OUT_DIR"), "/clause_cases.json")));
    let mut run = run("clause-diagnostics", DIAGNOSTICS_HELD);
    for c in corpus["cases"].as_array().into_iter().flatten() {
        let kind = c["kind"].as_str().unwrap_or("render");
        if kind != "parse" && kind != "render" || through_host(c) {
            continue;
        }
        if c["expected"].get("refusal").is_some() {
            continue;
        }
        let id = c["id"].as_str().unwrap_or("");
        // CC-1475 is a parse-only assertion: its omitted tree copy reports
        // nothing. Rendering the same input has an independent HTML budget.
        if id == "CC-1475" {
            continue;
        }
        let opts = options(&c["options"], c.get("files"));
        let out = if let Some(tree) = c.get("tree") {
            let read = carve::reader::read_tree_value(tree.clone())
                .unwrap_or_else(|e| panic!("{id}: {e}"));
            carve::render_tree_with_diagnostics(read.document(), &opts).unwrap()
        } else {
            carve::render_with_diagnostics(c["input"].as_str().unwrap_or(""), &opts)
        };
        let expected = &c["expected"];
        for d in expected["diagnostics"].as_array().into_iter().flatten() {
            run.check(
                id,
                &format!(
                    "diagnostic:{}",
                    d.as_str().or_else(|| d["code"].as_str()).unwrap_or("")
                ),
                out.diagnostics.iter().any(|got| diagnostic_agrees(d, got)),
                || format!("expected {d}; got {:?}", out.diagnostics),
            );
        }
        for code in expected["notReported"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            run.check(
                id,
                "notReported",
                !out.diagnostics.iter().any(|got| got.code == code),
                || format!("unexpected {code}; got {:?}", out.diagnostics),
            );
        }
        if expected["diagnosticsComplete"] == true {
            let wanted = expected["diagnostics"].as_array().map_or(0, Vec::len);
            // The record of a parse case holds no render losses, which this render adds.
            let found = out
                .diagnostics
                .iter()
                .filter(|got| kind != "parse" || got.channel == "parse")
                .count();
            run.check(id, "diagnosticsComplete", found == wanted, || {
                format!("expected {wanted} findings; got {:?}", out.diagnostics)
            });
        }
        if expected["diagnosticsOrdered"] == true {
            let wanted = expected["diagnostics"].as_array().into_iter().flatten();
            run.check(
                id,
                "diagnosticsOrdered",
                wanted
                    .zip(&out.diagnostics)
                    .all(|(d, got)| diagnostic_agrees(d, got)),
                || format!("findings out of order: {:?}", out.diagnostics),
            );
        }
    }
    run.finish("clause-diagnostics");
}

#[test]
fn c2_t_005_core_render_refusals() {
    let corpus = parse_json(include_str!(concat!(env!("OUT_DIR"), "/clause_cases.json")));
    let mut run = run("core-refusals", REFUSALS_HELD);
    for id in ["CC-512", "CC-513", "CC-514"] {
        let c = corpus["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap();
        let opts = options(&c["options"], None);
        let ok = if let Some(tree) = c.get("tree") {
            carve::reader::read_tree_value(tree.clone()).is_err()
        } else {
            carve::try_render(c["input"].as_str().unwrap_or(""), &opts).is_err()
        };
        run.check(id, "refusal", ok, || {
            format!("expected {}", c["expected"]["refusal"])
        });
    }
    run.finish("core-refusals");
}

/// The fixtures of `spec/0.2/trees/` (copied to `spec-trees/`), as the tree
/// gate of `ast.md` reads them: each source gives its tree with positions.
#[test]
fn c2_a_tree_gate_fixtures() {
    let mut run = run("trees", TREES_HELD);
    for name in [
        "examples-syntax-blocks",
        "examples-syntax-inline",
        "examples-html",
        "examples-writer",
        "examples-includes",
        "positions",
    ] {
        let path = format!("{}/spec-trees/{name}.json", env!("CARGO_MANIFEST_DIR"));
        let v = parse_json(&std::fs::read_to_string(path).unwrap_or_default());
        for t in v["trees"].as_array().into_iter().flatten() {
            let id = t["id"].as_str().unwrap_or("");
            let files = t.get("files").map(|f| {
                let wrapped: serde_json::Map<String, Value> = f
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(k, v)| (k.clone(), serde_json::json!({ "text": v })))
                    .collect();
                Value::Object(wrapped)
            });
            let files =
                files.or_else(|| (name == "examples-includes").then(|| serde_json::json!({})));
            let opts = options(&t["options"], files.as_ref());
            let input = t["source"].as_str().unwrap_or("");
            let got = parse_json(&carve::tree_json(input, &opts));
            let (want, got) = (sorted(&t["tree"]), sorted(&got));
            // A `fails` tree is one the position check refuses (C2-A-145), so the parser must not give it.
            if t.get("fails").is_some() {
                run.check(id, "refused tree", want != got, || {
                    format!("{input}\n--- the parser gives the refused tree\n{got}")
                });
                continue;
            }
            run.check(id, "tree", want == got, || {
                format!("{input}\n--- expected\n{want}\n--- got\n{got}")
            });
        }
    }
    run.finish("trees");
}

/// C2-L-023: blocks Examples 267 and 268 have equal trees (C2-A-162).
#[test]
fn c2_l_023_examples_267_and_268_have_equal_trees() {
    let tree = |s: &str| {
        let mut v = parse_json(&carve::tree_json(s, &RenderOptions::default()));
        without_pos(&mut v);
        v.as_object_mut().map(|m| m.remove("srcByteLength"));
        sorted(&v)
    };
    assert_eq!(
        tree("| a | b |\n| 1 | 2 |"),
        tree("{table header-rows=0}\n```csv\na,b\n1,2\n```")
    );
}
