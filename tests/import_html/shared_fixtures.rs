//! Shared 0.2 HTML import fixtures, with a stale-failure ratchet.
use crate::holds::Gate;
use carve::api::{self, Error, ImportAdapter, ImportOptions};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use std::collections::BTreeSet;

#[derive(Deserialize)]
struct Manifest {
    formats: Formats,
}

#[derive(Deserialize)]
struct Formats {
    html: Format,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Format {
    files: Vec<String>,
    expected_fails: ExpectedFails,
}

#[derive(Deserialize)]
struct ExpectedFails {
    rs: Vec<String>,
}

#[derive(Deserialize)]
struct CaseFile {
    format: String,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    id: String,
    input: String,
    options: FixtureOptions,
    expected: Expected,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(deny_unknown_fields)]
struct FixtureOptions {
    #[serde(default)]
    raw_html: bool,
    adapter: Option<String>,
    #[serde(default)]
    list_table: bool,
    #[serde(default)]
    labels: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    allow_losses: Vec<String>,
    #[serde(default)]
    strict_losses: bool,
    max_losses: Option<usize>,
    max_nodes: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Expected {
    tree: Option<Box<RawValue>>,
    refusal: Option<String>,
    carve: Option<String>,
    losses: Vec<Loss>,
    #[serde(default)]
    losses_complete: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct DocumentProjection {
    #[serde(rename = "type")]
    kind: String,
    ast_version: String,
    children: Vec<Box<RawValue>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    lang: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dir: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    attrs: Option<Box<RawValue>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    extensions: Option<Box<RawValue>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<Box<RawValue>>,
}

#[derive(Deserialize)]
struct Loss {
    code: String,
    path: Option<String>,
    range: Option<ExpectedRange>,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct ExpectedRange {
    start_offset: usize,
    end_offset: usize,
}

fn fixture<T: for<'de> Deserialize<'de>>(name: &str) -> T {
    let path = format!(
        "{}/spec-conformance/import/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_slice(&std::fs::read(path).expect("fixture file")).expect("fixture JSON")
}

fn options(fixture: &FixtureOptions) -> ImportOptions {
    let mut options = ImportOptions::default();
    options.raw_html = fixture.raw_html;
    options.list_table = fixture.list_table;
    options.labels = fixture.labels.clone();
    options.allow_losses.clone_from(&fixture.allow_losses);
    options.strict_losses = fixture.strict_losses;
    if let Some(max_losses) = fixture.max_losses {
        options.max_losses = max_losses;
    }
    options.max_nodes = fixture.max_nodes;
    if let Some(adapter) = &fixture.adapter {
        options.adapter = ImportAdapter::from_name(adapter).expect("known adapter");
    }
    options
}

fn loss_matches(want: &Loss, got: &api::Entry) -> bool {
    want.code == got.code.as_str()
        && want
            .path
            .as_ref()
            .is_none_or(|path| got.path.as_ref() == Some(path))
        && want.range.as_ref().is_none_or(|range| {
            got.range.is_some_and(|got| {
                got.start_offset == range.start_offset && got.end_offset == range.end_offset
            })
        })
}

fn check_case(case: &Case) -> Vec<String> {
    let result = api::import_document(&case.input, &options(&case.options));
    let mut problems = Vec::new();
    if let Some(refusal) = &case.expected.refusal {
        if result.as_ref().err().map(Error::category) != Some(refusal.as_str()) {
            problems.push(format!("refusal: expected {refusal}, got {result:?}"));
        }
        return problems;
    }
    let Ok(imported) = result else {
        return vec![format!("unexpected refusal: {result:?}")];
    };
    let want_doc: DocumentProjection =
        serde_json::from_str(case.expected.tree.as_ref().expect("tree").get())
            .expect("fixture document");
    let mut positions_off = api::EncodeOptions::default();
    positions_off.positions = false;
    let got_json = api::encode_tree_with(&imported.tree, positions_off);
    let mut got_doc: DocumentProjection =
        serde_json::from_str(&got_json).expect("imported document");
    if want_doc.extensions.is_none() {
        got_doc.extensions = None;
    }
    if want_doc.data.is_none() {
        got_doc.data = None;
    }
    let want_tree = api::decode_tree(&serde_json::to_string(&want_doc).expect("fixture JSON"))
        .expect("fixture tree");
    let got_tree = api::decode_tree(&serde_json::to_string(&got_doc).expect("imported JSON"))
        .expect("imported tree");
    let want = api::encode_tree_with(&want_tree, positions_off);
    let got = api::encode_tree_with(&got_tree, positions_off);
    if got != want {
        problems.push(format!("tree: expected {want}, got {got}"));
    }
    if let Some(source) = &case.expected.carve
        && &imported.source != source
    {
        problems.push(format!(
            "source: expected {source:?}, got {:?}",
            imported.source
        ));
    }
    let mut remaining = imported.diagnostics;
    for wanted in &case.expected.losses {
        if let Some(index) = remaining.iter().position(|got| loss_matches(wanted, got)) {
            remaining.remove(index);
        } else {
            problems.push(format!("missing loss: {}; got {remaining:?}", wanted.code));
        }
    }
    if case.expected.losses_complete && !remaining.is_empty() {
        problems.push(format!("extra losses: {remaining:?}"));
    }
    problems
}

/// Cases this engine passes that the spec copy still lists as rs expected failures; the spec
/// ratchets them later, and the guard below asks for the entry to go with the next pin.
const PASSING_AHEAD_OF_SPEC: &[&str] = &[
    // carve#7441: data-carve-ref-attrs and the C2-H-185 read-back with own attributes.
    "ticket-carve-7441",
];

#[test]
fn shared_html_import_cases() {
    let manifest: Manifest = fixture("manifest.json");
    let html = manifest.formats.html;
    for id in PASSING_AHEAD_OF_SPEC {
        assert!(
            html.expected_fails.rs.iter().any(|held| held == id),
            "{id} is no longer an rs expected failure at this pin: drop it from PASSING_AHEAD_OF_SPEC"
        );
    }
    let held: Vec<&str> = html
        .expected_fails
        .rs
        .iter()
        .map(String::as_str)
        .filter(|id| !PASSING_AHEAD_OF_SPEC.contains(id))
        .collect();
    let mut gate = Gate::by_id("shared HTML import", &held);
    let mut seen = BTreeSet::new();
    for name in html.files {
        let file: CaseFile = fixture(&name);
        assert_eq!(file.format, "html");
        for case in file.cases {
            assert!(
                seen.insert(case.id.clone()),
                "duplicate fixture {}",
                case.id
            );
            gate.problems(&case.id, &check_case(&case));
        }
    }
    assert_eq!(seen.len(), 2048, "shared HTML fixture count");
    gate.finish();
}
