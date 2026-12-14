//! Shared 0.2 HTML import fixtures, with a stale-failure ratchet.
use crate::holds::Gate;
use carve::api::{
    self, Abbreviations, AlignmentClasses, ImportAdapter, ImportFormat, ImportOptions,
};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
struct Manifest {
    formats: BTreeMap<String, Format>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Format {
    files: Vec<String>,
    #[serde(rename = "from")]
    from_name: Option<String>,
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
    #[serde(rename = "inputParts")]
    input_parts: Option<Vec<InputPart>>,
    options: FixtureOptions,
    expected: Expected,
}

#[derive(Deserialize)]
struct InputPart {
    text: String,
    repeat: usize,
}

impl Case {
    fn source(&self) -> Cow<'_, str> {
        let Some(parts) = &self.input_parts else {
            return Cow::Borrowed(&self.input);
        };
        assert!(self.input.is_empty(), "inputParts replaces input");
        let mut source = String::new();
        for part in parts {
            for _ in 0..part.repeat {
                source.push_str(&part.text);
            }
        }
        Cow::Owned(source)
    }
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
    alignment_classes: FixtureAlignmentClasses,
    #[serde(default)]
    allow_losses: Vec<String>,
    #[serde(default)]
    strict_losses: bool,
    max_losses: Option<usize>,
    max_nodes: Option<usize>,
    math: Option<bool>,
    attributes: Option<bool>,
    /// Only adds construct assessments, which the contract does not compare.
    #[serde(rename = "constructs")]
    _constructs: Option<bool>,
    fenced_divs: Option<bool>,
    inline_footnotes: Option<bool>,
    abbreviations: Option<bool>,
    highlight: Option<bool>,
    superscript: Option<bool>,
    preserve_heading_ids: Option<Vec<String>>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct FixtureAlignmentClasses {
    left: Option<String>,
    center: Option<String>,
    right: Option<String>,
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

fn options(fixture: &FixtureOptions) -> Result<ImportOptions, api::Error> {
    let mut options = ImportOptions::default();
    options.raw_html = fixture.raw_html;
    options.list_table = fixture.list_table;
    options.alignment_classes = AlignmentClasses {
        left: fixture.alignment_classes.left.clone(),
        center: fixture.alignment_classes.center.clone(),
        right: fixture.alignment_classes.right.clone(),
    };
    if !fixture.labels.is_empty() {
        let mut labels = carve::api::Labels::default();
        for (key, text) in &fixture.labels {
            labels.set(key, text.as_str())?;
        }
        options.labels = Some(labels);
    }
    options.allow_losses = fixture
        .allow_losses
        .iter()
        .map(|code| carve::api::DiagnosticCode::from_catalog(code).expect("catalog code"))
        .collect();
    options.strict_losses = fixture.strict_losses;
    if let Some(max_losses) = fixture.max_losses {
        options.max_losses = max_losses;
    }
    options.max_nodes = fixture.max_nodes;
    options.math = fixture.math.unwrap_or(false);
    let dialect = &mut options.dialect;
    dialect.highlight = fixture.highlight.unwrap_or(false);
    dialect.superscript = fixture.superscript.unwrap_or(false);
    dialect.fenced_divs = fixture.fenced_divs.unwrap_or(false);
    dialect.attributes = fixture.attributes.unwrap_or(false);
    dialect.inline_footnotes = fixture.inline_footnotes.unwrap_or(false);
    dialect.abbreviations = match fixture.abbreviations {
        None => Abbreviations::Auto,
        Some(true) => Abbreviations::On,
        Some(false) => Abbreviations::Off,
    };
    if let Some(adapter) = &fixture.adapter {
        options.adapter = adapter.parse::<ImportAdapter>().expect("known adapter");
    }
    Ok(options)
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

fn tree_problem(expected: &RawValue, imported: &api::Imported) -> Option<String> {
    let want_doc: DocumentProjection =
        serde_json::from_str(expected.get()).expect("fixture document");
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
    let want_tree = api::decode_tree(
        &serde_json::to_string(&want_doc).expect("fixture JSON"),
        &api::TreeReadOptions::default(),
    )
    .expect("fixture tree");
    let got_tree = api::decode_tree(
        &serde_json::to_string(&got_doc).expect("imported JSON"),
        &api::TreeReadOptions::default(),
    )
    .expect("imported tree");
    let want = api::encode_tree_with(&want_tree, positions_off);
    let got = api::encode_tree_with(&got_tree, positions_off);
    (got != want).then(|| format!("tree: expected {want}, got {got}"))
}

fn loss_problems(expected: &Expected, imported: api::Imported) -> Vec<String> {
    let mut problems = Vec::new();
    let mut remaining: Vec<_> = imported
        .diagnostics
        .into_iter()
        .filter(|entry| entry.channel != api::DiagnosticChannel::ImportAssessment)
        .collect();
    for wanted in &expected.losses {
        if let Some(index) = remaining.iter().position(|got| loss_matches(wanted, got)) {
            remaining.remove(index);
        } else {
            problems.push(format!("missing loss: {}; got {remaining:?}", wanted.code));
        }
    }
    if expected.losses_complete && !remaining.is_empty() {
        problems.push(format!("extra losses: {remaining:?}"));
    }
    problems
}

/// Pinned fixtures whose expected bytes a later fix moved, as carve-js and carve main already have them. Each entry
/// gives the bytes that replace the pinned `carve` and drops its losses; drop the entry once the fixture at the pin
/// agrees.
const CORRECTED_AHEAD_OF_PIN: &[(&str, &str)] = &[];

fn check_case(case: &Case, format: ImportFormat) -> Vec<String> {
    if let Some((_, carve)) = CORRECTED_AHEAD_OF_PIN.iter().find(|(id, _)| *id == case.id) {
        assert!(
            case.expected.carve.as_deref() != Some(carve),
            "{} agrees at the pin; drop it from CORRECTED_AHEAD_OF_PIN",
            case.id
        );
        let corrected = Expected {
            tree: case.expected.tree.clone(),
            refusal: None,
            carve: Some((*carve).to_owned()),
            losses: Vec::new(),
            losses_complete: true,
        };
        return check_expected(case, &corrected, format);
    }
    check_expected(case, &case.expected, format)
}

fn check_expected(case: &Case, expected: &Expected, format: ImportFormat) -> Vec<String> {
    let source = case.source();
    let result = options(&case.options).and_then(|mut opts| {
        opts.from = format;
        opts.preserve_heading_ids
            .clone_from(&case.options.preserve_heading_ids);
        api::import_document(&source, &opts)
    });
    if let Some(refusal) = &expected.refusal {
        return if result.as_ref().err().map(|e| e.category().as_str()) == Some(refusal.as_str()) {
            Vec::new()
        } else {
            vec![format!("refusal: expected {refusal}, got {result:?}")]
        };
    }
    let Ok(imported) = result else {
        return vec![format!("unexpected refusal: {result:?}")];
    };
    let mut problems = Vec::new();
    if let Some(expected_tree) = &expected.tree {
        problems.extend(tree_problem(expected_tree, &imported));
    }
    if let Some(source) = &expected.carve
        && &imported.source != source
    {
        problems.push(format!(
            "source: expected {source:?}, got {:?}",
            imported.source
        ));
    }
    problems.extend(loss_problems(expected, imported));
    problems
}

#[test]
fn shared_html_import_cases() {
    // Some generated import fixtures have deep trees. The test harness's
    // default thread stack is smaller than the importer needs for these cases.
    std::thread::Builder::new()
        .name("shared import fixtures".into())
        .stack_size(32 * 1024 * 1024)
        .spawn(run_shared_import_cases)
        .expect("fixture thread")
        .join()
        .expect("fixture run");
}

/// Holds of the pinned manifest that carve-rs passes ahead of the pin, with the carve PR that retires them. Once the
/// pin carries that PR the id is no longer held, and the run asks to drop it here.
const RETIRED_AHEAD_OF_PIN: &[(&str, &str)] = &[
    ("ticket-carve-7508", "carve#7508"),
    ("ticket-carve-js-6556", "carve#7508"),
    ("test-gfm-c5325d1c32", "carve#7444"),
    ("test-gfm-5882aeeb6c", "carve#7444"),
    ("ticket-carve-7444-taken", "carve#7444"),
    ("test-bbcode-ad97b70dc2", "carve#7833"),
    ("test-djot-a38e6e53f5", "carve#7930"),
    ("test-djot-ffd3c002e7", "carve#7930"),
    ("ticket-carve-7833-hr-in-strong", "carve#7833"),
    ("ticket-carve-7833-inline-inside-flattened", "carve#7833"),
    ("ticket-carve-7833-link-host", "carve#7833"),
    ("ticket-carve-7833-list-in-strong", "carve#7833"),
    ("ticket-carve-7833-nested-blocks", "carve#7833"),
    ("ticket-carve-7833-quote-in-emphasis", "carve#7833"),
    ("ticket-carve-7833-strict-allowed", "carve#7833"),
    ("ticket-carve-7833-style-host", "carve#7833"),
    ("ticket-carve-7833-two-inline-hosts", "carve#7833"),
    ("ticket-carve-7827", "carve#7827 Rust note-call scope fix"),
    ("ticket-carve-8177", "carve-rs#5943 (carve#8177)"),
    (
        "ticket-carve-8177-repeated-key",
        "carve-rs#5943 (carve#8177)",
    ),
    ("test-gfm-d7b936bd7b", "carve-rs#5346 hold retirement"),
    ("test-gfm-48429be288", "carve-rs#5563 hold retirement"),
    ("ticket-carve-rs-5346", "carve-rs#5346 hold retirement"),
    ("ticket-carve-rs-5348", "carve-rs#5348 hold retirement"),
    ("test-gfm-2db1294593", "carve-rs#5575 hold retirement"),
    ("test-gfm-3bc5e6a15c", "carve-rs#5575 hold retirement"),
    ("test-gfm-a33ffae3bf", "carve-rs#5575 hold retirement"),
    ("test-gfm-f84b587fc5", "carve-rs#5575 hold retirement"),
    ("test-gfm-fa3fb96a29", "carve-rs#5575 hold retirement"),
    (
        "test-commonmark-3896038f78",
        "carve-rs#5578 hold retirement",
    ),
    (
        "test-commonmark-f1072eb0b0",
        "carve-rs#5578 hold retirement",
    ),
    ("test-gfm-ebb381e9fc", "carve-rs#5578 hold retirement"),
    ("test-gfm-edfd8d8f05", "carve-rs#5578 hold retirement"),
    ("ticket-carve-7872", "carve#7872 rs expected-fail entry"),
    (
        "ticket-carve-7872-words",
        "carve#7872 rs expected-fail entry",
    ),
    (
        "ticket-carve-7876-strong-closer",
        "carve#7876 rs expected-fail entry",
    ),
    (
        "ticket-carve-7876-strong-slash",
        "carve-rs#5658 (Stage B escape bytes)",
    ),
    (
        "ticket-carve-7876-brace-strong",
        "carve-rs#5658 (Stage B escape bytes)",
    ),
    ("ticket-carve-8177", "carve#8177"),
    ("ticket-carve-8177-repeated-key", "carve#8177"),
    (
        "ticket-carve-7609-paragraph",
        "carve-rs#5969 ahead of this pin",
    ),
    (
        "ticket-carve-7609-existing-class",
        "carve-rs#5969 ahead of this pin",
    ),
    (
        "ticket-carve-6273-google-docs",
        "carve-rs#5970 ahead of this pin",
    ),
    (
        "ticket-carve-6273-google-docs-duplicate-weight",
        "carve-rs#5970 ahead of this pin",
    ),
    (
        "ticket-carve-6273-google-docs-nested-normal",
        "carve-rs#5970 ahead of this pin",
    ),
    (
        "ticket-carve-6273-google-docs-normal-italic",
        "carve-rs#5970 ahead of this pin",
    ),
    ("ticket-carve-6273-word", "carve-rs#5970 ahead of this pin"),
    (
        "ticket-carve-6273-word-alpha-overflow",
        "carve-rs#5970 ahead of this pin",
    ),
    (
        "ticket-carve-6273-word-alphabetic-i",
        "carve-rs#5970 ahead of this pin",
    ),
    (
        "ticket-carve-6273-word-bookmark",
        "carve-rs#5970 ahead of this pin",
    ),
    (
        "ticket-carve-6273-word-comment",
        "carve-rs#5970 ahead of this pin",
    ),
    (
        "ticket-carve-6273-word-compound-marker",
        "carve-rs#5970 ahead of this pin",
    ),
    (
        "ticket-carve-6273-word-css-semicolon",
        "carve-rs#5970 ahead of this pin",
    ),
    (
        "ticket-carve-6273-word-delimiter",
        "carve-rs#5970 ahead of this pin",
    ),
    (
        "ticket-carve-6273-word-gap",
        "carve-rs#5970 ahead of this pin",
    ),
    (
        "ticket-carve-6273-word-heading",
        "carve-rs#5970 ahead of this pin",
    ),
    (
        "ticket-carve-6273-word-later-roman",
        "carve-rs#5970 ahead of this pin",
    ),
    (
        "ticket-carve-6273-word-letter",
        "carve-rs#5970 ahead of this pin",
    ),
    (
        "ticket-carve-6273-word-level-root",
        "carve-rs#5970 ahead of this pin",
    ),
    (
        "ticket-carve-6273-word-nested-roman",
        "carve-rs#5970 ahead of this pin",
    ),
    (
        "ticket-carve-6273-word-parenthesized",
        "carve-rs#5970 ahead of this pin",
    ),
    (
        "ticket-carve-6273-word-raw-comment",
        "carve-rs#5970 ahead of this pin",
    ),
    (
        "ticket-carve-6273-word-roman",
        "carve-rs#5970 ahead of this pin",
    ),
    (
        "ticket-carve-8233-link-normal",
        "carve-rs#5973 ahead of this pin",
    ),
    (
        "ticket-carve-8233-nested-italic",
        "carve-rs#5973 ahead of this pin",
    ),
    (
        "ticket-carve-8233-normal-style",
        "carve-rs#5973 ahead of this pin",
    ),
];

fn run_shared_import_cases() {
    let manifest: Manifest = fixture("manifest.json");
    let all_held: BTreeSet<&str> = manifest
        .formats
        .values()
        .flat_map(|entry| entry.expected_fails.rs.iter().map(String::as_str))
        .collect();
    for (id, retired_by) in RETIRED_AHEAD_OF_PIN {
        assert!(
            all_held.contains(id),
            "{id} is no longer held at the pin ({retired_by}); drop it from RETIRED_AHEAD_OF_PIN"
        );
    }
    for (name, entry) in &manifest.formats {
        let from_name = entry.from_name.as_deref().unwrap_or(name);
        let format = ImportFormat::from_name(from_name).expect("supported fixture format");
        let held: Vec<&str> = entry
            .expected_fails
            .rs
            .iter()
            .map(String::as_str)
            .filter(|id| {
                !RETIRED_AHEAD_OF_PIN
                    .iter()
                    .any(|(retired, _)| retired == id)
            })
            .collect();
        let mut gate = Gate::by_id(&format!("shared {name} import"), &held);
        let mut seen = BTreeSet::new();
        for file_name in &entry.files {
            let file: CaseFile = fixture(file_name);
            assert_eq!(&file.format, name);
            for case in file.cases {
                assert!(
                    seen.insert(case.id.clone()),
                    "duplicate fixture {}",
                    case.id
                );
                gate.problems(&case.id, &check_case(&case, format));
            }
        }
        assert!(!seen.is_empty(), "empty shared {name} fixture set");
        gate.finish();
    }
}
