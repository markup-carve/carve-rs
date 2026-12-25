//! Shared 0.2 HTML import fixtures, with a stale-failure ratchet.
use crate::holds::Gate;
use crate::written_source::conforms;
use carve::api::{
    self, Abbreviations, AlignmentClasses, FormatOptions, ImportAdapter, ImportFormat,
    ImportOptions,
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

fn loss_problems(expected: &Expected, diagnostics: Vec<api::Entry>) -> Vec<String> {
    let mut problems = Vec::new();
    let mut remaining: Vec<_> = diagnostics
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
/// gives the bytes that replace the pinned `carve` and drops its tree and losses; drop the entry once the fixture at
/// the pin agrees.
const CORRECTED_AHEAD_OF_PIN: &[(&str, &str)] = &[
    // carve#3323: a definition follows the case of its heading like an inline link.
    (
        "test-gfm-a8f0db2a02",
        "= Install Steps\n\n[steps][go]\n\n[go]: #Install-Steps\n",
    ),
    // carve#8604: a braced comment parts a code or math span from the raw span behind it.
    ("test-gfm-0233ab4105", "\\![l](/u) `c`{%%}`<b>`{=html}\n"),
    ("test-gfm-3d9afcef27", "\\$`c`{%%}`<b>`{=html}\n"),
    ("test-gfm-5caf2d879f", "a\\^[l](/u) `c`{%%}`<b>`{=html}\n"),
    (
        "test-gfm-662ab9bfd1",
        "|= ID |= Text |\n| A | See \\[Page]\\[]. |\n\n|= ID |= Text |\n| B | a -\\--\\-\\--\\--\\--\\- b |\n\n|= ID |= What you wrote |= 0.1 |= 0.2 now and tool |\n| U-368 | Under C2-B-118, a backtick in the info string of a backtick fence: `` ```js ` `` above ` ``` ` *SILENT* | A code block with the language: `<pre><code class=\"language-js\"></code></pre>`. | The line is no opener and is paragraph text, and the next run opens a code block to the end of its container: `<p>```js `{%%}`</p>`{=html}`and`{%%}`<pre>`{=html}`<code>`{=html}`</code>`{=html}`</pre>`{=html}\\`. Remove the backtick from the info string, ` ```js`; rewrite |\n",
    ),
    (
        "test-gfm-edfd8d8f05",
        "$$`x`{%%}`<b>`{=html}`<b>`{=html}\\$5\\$`x`\\$1\\$$`x`\\$y z\n",
    ),
    ("test-gfm-f004f76fa3", "\\$`c`\n\n`d`{%%}`<b>`{=html}\n"),
    ("test-gfm-f42725d1b9", "\\$`c` and `d`{%%}`<b>`{=html}\n"),
];

fn check_case(case: &Case, format: ImportFormat) -> Vec<String> {
    if let Some((_, carve)) = CORRECTED_AHEAD_OF_PIN.iter().find(|(id, _)| *id == case.id) {
        assert!(
            case.expected.carve.as_deref() != Some(carve),
            "{} agrees at the pin; drop it from CORRECTED_AHEAD_OF_PIN",
            case.id
        );
        let corrected = Expected {
            tree: None,
            refusal: None,
            carve: Some((*carve).to_owned()),
            losses: Vec::new(),
            // The fragment fixup is a hint, not a loss.
            losses_complete: case.id != "test-gfm-a8f0db2a02",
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
    let losses = loss_problems(expected, imported.diagnostics);
    if let Some(source) = &expected.carve
        && !conforms(
            source,
            &imported.source,
            losses.is_empty(),
            &FormatOptions::default(),
        )
    {
        problems.push(format!(
            "source: expected {source:?}, got {:?}",
            imported.source
        ));
    }
    problems.extend(losses);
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
    ("ticket-carve-7833-hr-in-strong", "carve#7833"),
    ("ticket-carve-7833-inline-inside-flattened", "carve#7833"),
    ("ticket-carve-7833-link-host", "carve#7833"),
    ("ticket-carve-7833-list-in-strong", "carve#7833"),
    ("ticket-carve-7833-nested-blocks", "carve#7833"),
    ("ticket-carve-7833-quote-in-emphasis", "carve#7833"),
    ("ticket-carve-7833-strict-allowed", "carve#7833"),
    ("ticket-carve-7833-style-host", "carve#7833"),
    ("ticket-carve-7833-two-inline-hosts", "carve#7833"),
    ("ticket-carve-rs-5381", "carve#8757"),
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
    // C2-W-146: enforce the updated importer spellings from the shared manifest.
    ("cc-3244", "carve#8376"),
    ("cc-3244-misnested", "carve#8376"),
    ("cc-3245", "carve#8376"),
    ("row-losses-data-carve-raw", "carve#8376"),
    ("row-policy-stray-closer", "carve#8376"),
    ("row-tags-noparse", "carve#8376"),
    (
        "shared-import-gfm-angle-autolink-template-7476",
        "carve#8376",
    ),
    (
        "shared-import-markdown-angle-autolink-template-7476",
        "carve#8376",
    ),
    ("sweep-35", "carve#8376"),
    ("sweep-gfm-568c925963", "carve#8376"),
    ("sweep-gfm-5b08103d81", "carve#8376"),
    ("test-bbcode-0466127fc5", "carve#8376"),
    ("test-bbcode-0723eaf938", "carve#8376"),
    ("test-bbcode-1528277eb2", "carve#8376"),
    ("test-bbcode-36197294cb", "carve#8376"),
    ("test-bbcode-3b536c2abf", "carve#8376"),
    ("test-bbcode-406f224cc1", "carve#8376"),
    ("test-bbcode-9b1fe81157", "carve#8376"),
    ("test-bbcode-bc3f37f208", "carve#8376"),
    ("test-bbcode-bc40bf4c88", "carve#8376"),
    ("test-bbcode-bf7e116a03", "carve#8376"),
    ("test-bbcode-fa1ca777d6", "carve#8376"),
    ("test-commonmark-3ced2076f3", "carve#8376"),
    ("test-commonmark-47697409d9", "carve#8376"),
    ("test-commonmark-7f9beff535", "carve#8376"),
    ("test-commonmark-879172c835", "carve#8376"),
    ("test-djot-053c691095", "carve#8376"),
    ("test-djot-0a198013c1", "carve#8376"),
    ("test-djot-0f6ca3eb6a", "carve#8376"),
    ("test-djot-14f716a221", "carve#8376"),
    ("test-djot-1c3ba474c5", "carve#8376"),
    ("test-djot-1e8f06f0b1", "carve#8376"),
    ("test-djot-3be5c297b1", "carve#8376"),
    ("test-djot-3c63da94ab", "carve#8376"),
    ("test-djot-48282d0856", "carve#8376"),
    ("test-djot-58e564f49d", "carve#8376"),
    ("test-djot-5cd132fa1e", "carve#8376"),
    ("test-djot-60a15ca3fa", "carve#8376"),
    ("test-djot-63b68c0728", "carve#8376"),
    ("test-djot-654703c69d", "carve#8376"),
    ("test-djot-6fb19aee82", "carve#8376"),
    ("test-djot-78ce58dd80", "carve#8376"),
    ("test-djot-7c1742a16f", "carve#8376"),
    ("test-djot-7ca12329e4", "carve#8376"),
    ("test-djot-9f8db23c5b", "carve#8376"),
    ("test-djot-a0cee91076", "carve#8376"),
    ("test-djot-ab9bd3e261", "carve#8376"),
    ("test-djot-afac35b67c", "carve#8376"),
    ("test-djot-bda091242e", "carve#8376"),
    ("test-djot-be73f45f53", "carve#8376"),
    ("test-djot-c1ae2331a9", "carve#8376"),
    ("test-djot-cac70403d6", "carve#8376"),
    ("test-djot-ce0be89b4e", "carve#8376"),
    ("test-djot-d20c02cafe", "carve#8376"),
    ("test-djot-dfd740d9c4", "carve#8376"),
    ("test-djot-e8b21299c4", "carve#8376"),
    ("test-djot-f043e20491", "carve#8376"),
    ("test-gfm-037674cf64", "carve#8376"),
    ("test-gfm-03ae25a03c", "carve#8376"),
    ("test-gfm-06ee1e898a", "carve#8376"),
    ("test-gfm-0d8604c21a", "carve#8376"),
    ("test-gfm-261a04a0aa", "carve#8376"),
    ("test-gfm-2a2aa43676", "carve#8376"),
    ("test-gfm-2d87979049", "carve#8376"),
    ("test-gfm-31ca899e85", "carve#8376"),
    ("test-gfm-32d39bd311", "carve#8376"),
    ("test-gfm-4128bdc892", "carve#8376"),
    ("test-gfm-4af873f101", "carve#8376"),
    ("test-gfm-6556f18a42", "carve#8376"),
    ("test-gfm-6cca711275", "carve#8376"),
    ("test-gfm-77574f9c94", "carve#8376"),
    ("test-gfm-7955a4d300", "carve#8376"),
    ("test-gfm-8db8231cc0", "carve#8376"),
    ("test-gfm-96a1848ddc", "carve#8376"),
    ("test-gfm-9c46b9abbc", "carve#8376"),
    ("test-gfm-ac1ad91f1f", "carve#8376"),
    ("test-gfm-ac3d7045a8", "carve#8376"),
    ("test-gfm-b61f4c82a7", "carve#8376"),
    ("test-gfm-c8e03c8472", "carve#8376"),
    ("test-gfm-ce950ec423", "carve#8376"),
    ("test-gfm-e742748ce1", "carve#8376"),
    ("test-gfm-f18500f6c5", "carve#8376"),
    ("test-gfm-f2fa2d0126", "carve#8376"),
    ("test-html-f774f02cca", "carve#8376"),
    ("ticket-carve-7706-row", "carve#8376"),
    ("ticket-carve-7706-table", "carve#8376"),
    ("ticket-carve-7876-content-brace", "carve#8376"),
    ("ticket-carve-js-6190", "carve#8376"),
    ("ticket-carve-php-6503", "carve#8376"),
    ("ticket-carve-php-6626", "carve#8376"),
    ("ticket-carve-rs-5377", "carve#8376"),
    ("test-bbcode-d593880366", "carve-rs#6292"),
    ("test-djot-37d51a0574", "carve-rs#6292"),
    ("test-djot-53b17c6cde", "carve-rs#6292"),
    ("test-djot-59c2a4e6bb", "carve-rs#6292"),
    ("test-djot-6051412bab", "carve-rs#6292"),
    ("test-djot-ccdc08f776", "carve-rs#6292"),
    ("ticket-carve-php-6504", "carve-rs#6292"),
    ("ticket-carve-php-6606-note-heading", "carve-rs#6292"),
    ("ticket-carve-php-6585-long-label", "carve-rs#6292"),
];

/// `(fixture id, its cause)` of the pinned fixtures that a later ruling changes, until the pin moves past them.
const SUPERSEDED: &[(&str, &str)] = &[
    ("example-17", "carve#8724"),
    ("test-html-8484e8b355", "carve#8724"),
    ("test-html-a0453a2faf", "carve#8724"),
    ("test-html-e530b3a080", "carve#8724"),
    ("test-html-e84c849526-joined", "carve#8724"),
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
        let superseded = SUPERSEDED
            .iter()
            .map(|(id, _)| *id)
            .filter(|_| name == "html");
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
            .chain(superseded)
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
