//! PROVISIONAL standard extension `carve.tabs` through the JSON boundary
//! (C2-X-039 to C2-X-048, C2-X-056), driven by the clause cases that enable it.
use crate::common;
use crate::holds;
use crate::record::{RECORD_FIELDS, Record, Sources, assert_known_fields, check_record};

use carve::api;
use common::{parse_json, sorted};
use holds::Gate;
use serde_json::{Value, json};

/// Cases held, each with its cause; a held case must keep failing and be a case of the runner.
#[rustfmt::skip]
const HELD: &[&str] = &[
];

/// Cases of the standard extension corpus held: the headings of an included file (carve#8925).
const CORPUS_HELD: &[&str] = &["EXT-207", "EXT-208", "EXT-209", "EXT-210"];

fn call(request: &Value) -> Value {
    parse_json(&api::json::call(&request.to_string()))
}

/// A call with a resolver that serves exactly `files`, each under its name (includes.md, conventions).
fn call_serving(request: &Value, files: &Value) -> Value {
    let map: std::collections::BTreeMap<String, Vec<u8>> = files
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(name, f)| Some((name.clone(), f["text"].as_str()?.as_bytes().to_vec())))
        .collect();
    let resolver: carve::include::Resolver =
        std::sync::Arc::new(move |r: &carve::include::Request<'_>| {
            (map.get(r.path)
                .map(|bytes| (bytes.clone(), r.path.to_string()))
                .ok_or(carve::include::Cause::NotFound))
            .map(|(text, id)| carve::api::IncludeAnswer::new(text, id))
        });
    let includes = carve::include::Includes::new(resolver);
    parse_json(&api::json::call_with_includes(
        &request.to_string(),
        includes,
    ))
}

/// A call with the files of `case`, where it has some.
fn call_case(request: &Value, case: &Value) -> Value {
    match case.get("files") {
        Some(files) => call_serving(request, files),
        None => call(request),
    }
}

fn without_pos(v: &mut Value) {
    match v {
        Value::Object(m) => {
            m.remove("pos");
            m.values_mut().for_each(without_pos);
        }
        Value::Array(a) => a.iter_mut().for_each(without_pos),
        _ => {}
    }
}

/// The reply to `call` on the source or the tree of `case`.
fn reply(name: &str, case: &Value, options: &Value) -> Value {
    let mut request = json!({"call": name, "options": options});
    if let Some(host) = case.get("host") {
        request["host"] = host.clone();
    }
    // A render case gives either source or a tree.
    if case["tree"].is_object() {
        request["tree"] = case["tree"].clone();
    } else {
        request["source"] = case["input"].as_str().unwrap_or("").into();
    }
    call_case(&request, case)
}

/// The options of `case` that a parse takes.
fn parse_options(case: &Value) -> Value {
    let mut options = case["options"].clone();
    options.as_object_mut().map(|o| o.remove("renderers"));
    options
}

fn check_html(expected: &Value, out: &Value, failures: &mut Vec<String>) {
    let got = out["ok"]["html"].as_str().unwrap_or("");
    if let Some(html) = expected["html"].as_str().filter(|html| got != *html) {
        failures.push(format!(
            "html\n  want {html}\n  got  {got} {}",
            out["error"]
        ));
    }
    let piece = expected["htmlIncludes"].as_str();
    if let Some(piece) = piece.filter(|piece| !got.contains(piece)) {
        failures.push(format!("html lacks {piece}\n  got  {got} {}", out["error"]));
    }
}

/// Checks what `expected` states about the record of the reply `out`.
fn check_reported(case: &Value, out: &Value, failures: &mut Vec<String>) {
    let Some(entries) = out["ok"]["diagnostics"].as_array() else {
        failures.push(format!("no record: {}", out["error"]));
        return;
    };
    let record = Record {
        entries: entries.clone(),
        suppressed: out["ok"]["suppressedDiagnostics"].as_u64().unwrap_or(0),
    };
    let sources = Sources {
        input: case["input"].as_str().unwrap_or(""),
        files: case.get("files"),
    };
    check_record(
        &case["expected"],
        &record,
        &sources,
        &mut |field, ok, detail| {
            if !ok {
                failures.push(format!("{field}: {detail}"));
            }
        },
    );
}

/// Checks one case and returns a failure line, if any.
fn check(case: &Value) -> Option<String> {
    let id = case["id"].as_str().unwrap_or("");
    let expected = &case["expected"];
    assert_known_fields(id, expected, &["html", "htmlIncludes", "children"]);
    let states = |fields: &[&str]| fields.iter().any(|field| expected.get(field).is_some());
    let (html, record) = (states(&["html", "htmlIncludes"]), states(&RECORD_FIELDS));
    let parses = case["kind"] == "parse";
    let mut failures = Vec::new();
    if html || record && !parses {
        let out = reply("renderWithDiagnostics", case, &case["options"]);
        check_html(expected, &out, &mut failures);
        if record && !parses {
            check_reported(case, &out, &mut failures);
        }
    }
    if record && parses {
        let out = reply("parseWithDiagnostics", case, &parse_options(case));
        check_reported(case, &out, &mut failures);
    }
    if let Some(children) = expected.get("children") {
        let out = reply("parse", case, &parse_options(case));
        let mut got = out["ok"]["tree"]["children"].clone();
        without_pos(&mut got);
        let (want, got) = (sorted(children), sorted(&got));
        if want != got {
            failures.push(format!(
                "children\n  want {want}\n  got  {got} {}",
                out["error"]
            ));
        }
    }
    (!failures.is_empty()).then(|| format!("{id}: {}", failures.join("; ")))
}

fn pinned_cases() -> Vec<Value> {
    let text =
        std::fs::read_to_string(concat!(env!("OUT_DIR"), "/clause_cases.json")).unwrap_or_default();
    parse_json(&text)["cases"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| matches!(c["kind"].as_str(), Some("parse" | "render")))
        .filter(|c| c["options"].get("extensions").is_some() || c.get("host").is_some())
        .cloned()
        .collect()
}

#[test]
fn c2_x_039_the_pinned_tabs_cases() {
    let cases = pinned_cases();
    assert!(cases.len() >= 20, "{}", cases.len());
    let mut gate = Gate::by_id("extension clause cases", HELD);
    for case in &cases {
        let id = case["id"].as_str().unwrap_or("");
        let failure = check(case);
        gate.check(id, failure.is_none(), || failure.unwrap_or_default());
    }
    gate.finish();
}

/// The standard extension corpus through the boundary, as the readiness runner
/// replays it (C2-X-072: a bundle member listed beside its bundle registers once).
#[test]
fn the_pinned_extension_cases() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/spec-conformance/extensions.json"
    ))
    .unwrap_or_default();
    let corpus = parse_json(&text);
    let cases = corpus["cases"].as_array().cloned().unwrap_or_default();
    assert!(cases.len() >= 100, "{}", cases.len());
    let mut gate = Gate::by_id("extension corpus", CORPUS_HELD);
    for case in &cases {
        let id = case["id"].as_str().unwrap_or("");
        let failure = check(case);
        gate.check(id, failure.is_none(), || failure.unwrap_or_default());
    }
    gate.finish();
}

/// Ruling D6 (carve#6070): clause cases of the spec after the engine pin.
#[test]
fn c2_x_056_selected_tab_and_static_sections() {
    let tabs = |input: &str, mode: Option<&str>, renderer: bool, html: &str| {
        let mut options = json!({"extensions": ["carve.tabs"]});
        if renderer {
            options["renderers"] = json!({"carve.tabs": "standard"});
        }
        if let Some(mode) = mode {
            options["mode"] = mode.into();
        }
        json!({"id": input, "input": input, "options": options, "expected": {"html": html}})
    };
    let two = ":::: tabs\n::: tab \"Install\"\nRun setup.\n:::\n\n{selected}\n::: tab \"Use\"\nOpen the app.\n:::\n::::\n";
    let cases = [
        tabs(
            ":::: tabs\n::: tab \"Install\"\nRun.\n:::\n::::\n",
            Some("static"),
            true,
            "<div class=\"tabs\" role=\"group\" aria-label=\"Tabs\"><section class=\"tabs-panel\"><h3 class=\"tabs-label\">Install</h3><p>Run.</p></section></div>",
        ),
        tabs(
            ":::: tabs\n::: tab \"Install\"\nRun.\n:::\n::::\n",
            Some("static"),
            false,
            "<p><strong>Install</strong></p>\n<p>Run.</p>",
        ),
        tabs(
            ":::: tabs\n::: tab \"A\"\na\n:::\n{selected}\n::: tab \"B\"\nb\n:::\n::::\n",
            None,
            true,
            "<div class=\"tabs\" role=\"group\" aria-label=\"Tabs\"><input type=\"radio\" name=\"tabs-1\" id=\"tabs-1-0\"><label for=\"tabs-1-0\">A</label><input type=\"radio\" name=\"tabs-1\" id=\"tabs-1-1\" checked><label for=\"tabs-1-1\">B</label><div class=\"tab-panel\" role=\"group\" aria-label=\"A\"><p>a</p></div><div class=\"tab-panel\" role=\"group\" aria-label=\"B\"><p>b</p></div></div>",
        ),
        tabs(
            ":::: tabs\n::: tab \"A\"\na\n:::\n\n{selected}\n::: tab \"B\"\nb\n:::\n\n{selected}\n::: tab \"C\"\nc\n:::\n::::\n",
            None,
            true,
            "<div class=\"tabs\" role=\"group\" aria-label=\"Tabs\"><input type=\"radio\" name=\"tabs-1\" id=\"tabs-1-0\"><label for=\"tabs-1-0\">A</label><input type=\"radio\" name=\"tabs-1\" id=\"tabs-1-1\" checked><label for=\"tabs-1-1\">B</label><input type=\"radio\" name=\"tabs-1\" id=\"tabs-1-2\"><label for=\"tabs-1-2\">C</label><div class=\"tab-panel\" role=\"group\" aria-label=\"A\"><p>a</p></div><div class=\"tab-panel\" role=\"group\" aria-label=\"B\"><p>b</p></div><div class=\"tab-panel\" role=\"group\" aria-label=\"C\"><p>c</p></div></div>",
        ),
        tabs(
            ":::: tabs\n::: tab \"A\"\na\n:::\n\n{k=v}\n::: tab \"B\"\nb\n:::\n::::\n",
            None,
            true,
            "<div class=\"tabs\" role=\"group\" aria-label=\"Tabs\"><input type=\"radio\" name=\"tabs-1\" id=\"tabs-1-0\" checked><label for=\"tabs-1-0\">A</label><input type=\"radio\" name=\"tabs-1\" id=\"tabs-1-1\"><label for=\"tabs-1-1\">B</label><div class=\"tab-panel\" role=\"group\" aria-label=\"A\"><p>a</p></div><div class=\"tab-panel\" k=\"v\" role=\"group\" aria-label=\"B\"><p>b</p></div></div>",
        ),
        tabs(
            two,
            Some("static"),
            true,
            "<div class=\"tabs\" role=\"group\" aria-label=\"Tabs\"><section class=\"tabs-panel\"><h3 class=\"tabs-label\">Install</h3><p>Run setup.</p></section><section class=\"tabs-panel\"><h3 class=\"tabs-label\">Use</h3><p>Open the app.</p></section></div>",
        ),
    ];
    let mut gate = Gate::by_id("extension corpus", &[]);
    for case in &cases {
        let id = case["id"].as_str().unwrap_or("");
        let failure = check(case);
        gate.check(id, failure.is_none(), || failure.unwrap_or_default());
    }
    gate.finish();
}

#[test]
fn tabs_json_option_errors() {
    for options in [
        json!({"extensions": ["carve.nope"]}),
        json!({"extensions": "carve.tabs"}),
        json!({"extensions": ["carve.tabs"], "renderers": {"carve.tabs": "mine"}}),
        json!({"renderers": {"carve.tabs": "standard"}}),
    ] {
        let out = call(&json!({"call": "render", "source": "x", "options": options}));
        assert_eq!(out["error"]["name"], "CarveOptionError", "{options}");
    }
}

#[test]
fn the_tabs_renderer_reads_a_supplied_tree() {
    let tab = |title: &str, body: &str| {
        json!({"type": "block_extension", "name": "carve.tab", "version": "1", "children": [],
            "slots": {"title": [{"type": "text", "value": title}],
                "body": [{"type": "paragraph", "children": [{"type": "text", "value": body}]}]},
            "fallback": [{"type": "paragraph", "children": [{"type": "text", "value": body}]}]})
    };
    let tree = json!({"type": "document", "astVersion": "3.0",
        "extensions": [
            {"name": "carve.tab", "version": "1", "required": false, "slots": ["title", "body"]},
            {"name": "carve.tabs", "version": "1", "required": false, "slots": ["tabs"]}],
        "children": [{"type": "block_extension", "name": "carve.tabs", "version": "1", "children": [],
            "slots": {"tabs": [tab("A & B", "x")]},
            "fallback": [{"type": "paragraph", "children": [{"type": "text", "value": "x"}]}]}]});
    let out = call(&json!({"call": "renderWithDiagnostics", "tree": tree,
        "options": {"extensions": ["carve.tabs"], "renderers": {"carve.tabs": "standard"}}}));
    assert_eq!(
        out["ok"]["html"],
        "<div class=\"tabs\" role=\"group\" aria-label=\"Tabs\"><input type=\"radio\" name=\"tabs-1\" id=\"tabs-1-0\" checked><label for=\"tabs-1-0\">A &amp; B</label><div class=\"tab-panel\" role=\"group\" aria-label=\"A &amp; B\"><p>x</p></div></div>"
    );
    assert_eq!(out["ok"]["diagnostics"], json!([]));
}

/// C2-X-032, C2-A-135 (carve#8009): a render resolves the slots of a node
/// its renderer writes, so a reference link stored unresolved in a tab slot
/// writes the link, and a stale `href` there is overwritten.
#[test]
fn the_tabs_renderer_resolves_the_slots_of_a_supplied_tree() {
    let tree = |href: Option<&str>| {
        let mut link = json!({"type": "link", "key": "k", "namespace": "link", "refForm": "shortcut",
            "children": [{"type": "text", "value": "k"}]});
        if let Some(href) = href {
            link["href"] = href.into();
        }
        let body = json!([{"type": "paragraph", "children": [link]}]);
        let tab = json!({"type": "block_extension", "name": "carve.tab", "version": "1", "children": [],
            "slots": {"title": [{"type": "text", "value": "A"}], "body": body},
            "fallback": [{"type": "paragraph", "children": [{"type": "strong", "children": [{"type": "text", "value": "A"}]}]}]});
        json!({"type": "document", "astVersion": "3.0",
            "extensions": [
                {"name": "carve.tab", "version": "1", "required": false, "slots": ["title", "body"]},
                {"name": "carve.tabs", "version": "1", "required": false, "slots": ["tabs"]}],
            "children": [
                {"type": "block_extension", "name": "carve.tabs", "version": "1", "children": [],
                    "slots": {"tabs": [tab]}, "fallback": []},
                {"type": "link_reference_definition", "key": "k", "namespace": "link", "href": "/url"}]})
    };
    for href in [None, Some("/stale")] {
        let out = call(&json!({"call": "render", "tree": tree(href),
            "options": {"extensions": ["carve.tabs"], "renderers": {"carve.tabs": "standard"}}}));
        let html = out["ok"]["html"].as_str().unwrap_or_default();
        assert!(
            html.contains("<p><a href=\"/url\">k</a></p>"),
            "{href:?}: {out}"
        );
    }
}

/// C2-X-032: an extension node without a renderer inside the `children` of
/// a rendered spoiler is written by its fallback, so resolution visits that
/// fallback, not its own children.
#[test]
fn an_unrendered_extension_in_rendered_children_resolves_its_fallback() {
    let link = json!({"type": "link", "key": "k", "namespace": "link", "refForm": "shortcut",
        "children": [{"type": "text", "value": "k"}]});
    let other = json!({"type": "inline_extension", "name": "x.other", "version": "1",
        "children": [], "fallback": [link]});
    let tree = json!({"type": "document", "astVersion": "3.0",
        "extensions": [
            {"name": "carve.spoiler", "version": "1", "required": false, "slots": []},
            {"name": "x.other", "version": "1", "required": false, "slots": []}],
        "children": [
            {"type": "paragraph", "children": [{"type": "inline_extension", "name": "carve.spoiler",
                "version": "1", "children": [other], "fallback": []}]},
            {"type": "link_reference_definition", "key": "k", "namespace": "link", "href": "/url"}]});
    let out = call(&json!({"call": "render", "tree": tree,
        "options": {"extensions": ["carve.spoiler"], "renderers": {"carve.spoiler": "standard"}}}));
    assert_eq!(
        out["ok"]["html"], "<p><span class=\"spoiler\"><a href=\"/url\">k</a></span></p>",
        "{out}"
    );
}

/// C2-X-032 (carve#8009 review): an invalid swatch writes its `value` slot,
/// the view resolution visits, so a reference stored unresolved in it links.
#[test]
fn an_invalid_swatch_writes_its_resolved_value_slot() {
    let tree: Value = serde_json::from_str(r#"{"astVersion": "3.0", "children": [{"children": [{"type": "text", "value": "a "}, {"children": [], "fallback": [{"type": "text", "value": "x "}, {"children": [{"type": "text", "value": "k"}], "key": "k", "namespace": "link", "refForm": "shortcut", "type": "link"}], "name": "carve.colorSwatch", "props": {"value": "x k"}, "slots": {"value": [{"type": "text", "value": "x "}, {"children": [{"type": "text", "value": "k"}], "key": "k", "namespace": "link", "refForm": "shortcut", "type": "link"}]}, "source": {"body": "x [k]", "form": "inline", "name": "color"}, "type": "inline_extension", "version": "1"}, {"type": "text", "value": " b"}], "type": "paragraph"}, {"href": "/url", "key": "k", "namespace": "link", "type": "link_reference_definition"}], "extensions": [{"name": "carve.colorSwatch", "required": false, "slots": ["value"], "version": "1"}], "srcByteLength": 29, "stages": ["referenceResolution", "tableAlignment"], "type": "document"}"#).unwrap_or_default();
    let case = json!({"id": "swatch", "tree": tree,
        "options": {"extensions": ["carve.colorSwatch"], "renderers": {"carve.colorSwatch": "standard"}},
        "expected": {"html": "<p>a x <a href=\"/url\">k</a> b</p>"}});
    assert_eq!(check(&case), None);
}

/// C2-N-053 (carve#8009 review): a reference in a rendered tab slot of an
/// included file resolves against that file's definitions.
#[test]
fn a_rendered_slot_of_an_included_file_keeps_its_file_scope() {
    let case = json!({"id": "included tab",
        "input": "A [k].\n\n{{ b.crv }}\n\n[k]: /parent\n",
        "files": {"b.crv": {"text": ":::: tabs\n::: tab \"T\"\nIn [k].\n:::\n::::\n\n[k]: /included\n"}},
        "options": {"extensions": ["carve.tabs"], "renderers": {"carve.tabs": "standard"}},
        "expected": {"htmlIncludes": "In <a href=\"/included\">k</a>"}});
    assert_eq!(check(&case), None);
}

const TABS: &str = ":::: tabs\n::: tab \"A\"\nSome *x*\n:::\n\n::: tab \"B\"\n- y\n:::\n::::\n";

fn assert_clean(how: &str, written: &api::WriteResult) {
    assert_eq!(written.source, TABS, "{how}");
    assert!(
        written.diagnostics.is_empty(),
        "{how}: {:?}",
        written.diagnostics
    );
}

#[test]
fn format_parses_with_the_enabled_tabs_matcher() {
    let with_option = {
        let mut value = api::FormatOptions::default();
        value.extensions = vec!["carve.tabs".parse().expect("catalog extension")];
        value
    };
    let plain = api::Carve::new();
    assert_clean(
        "FormatOptions.extensions",
        &plain.format_with_diagnostics(TABS, &with_option).unwrap(),
    );
    let mut host = api::Carve::new();
    host.enable_standard(
        "carve.tabs".parse().expect("standard extension name"),
        carve::api::StandardOptions::new(),
    )
    .unwrap();
    assert_clean(
        "enable_standard",
        &host
            .format_with_diagnostics(TABS, &api::FormatOptions::default())
            .unwrap(),
    );
    let tree = host.parse(TABS, &api::ParseOptions::default()).unwrap();
    assert_clean(
        "write of a claimed tree",
        &host
            .write_with_diagnostics(&tree, &api::WriteOptions::default())
            .unwrap(),
    );
    let out = call(&json!({"call": "formatWithDiagnostics", "source": TABS,
        "options": {"extensions": ["carve.tabs"]}}));
    assert_eq!(out["ok"]["source"], TABS);
    assert_eq!(out["ok"]["diagnostics"], json!([]));
}

#[test]
fn tabs_renderer_host_mode() {
    let source = ":::: tabs\n::: tab \"A\"\na\n:::\n::::\n";
    let mut host = api::Carve::new();
    host.enable_standard(
        "carve.tabs".parse().expect("standard extension name"),
        api::StandardOptions::new()
            .with_renderer(true)
            .with_tabs_mode(api::extensions::TabsMode::Aria),
    )
    .unwrap();
    let html = host.render(source, &api::RenderOptions::default()).unwrap();
    assert!(html.contains("role=\"tablist\""), "{html}");
    assert!(html.contains("role=\"tabpanel\""), "{html}");
    assert_eq!(("other").parse::<api::extensions::TabsMode>().ok(), None);
}
