//! C2-A-026 (carve#7524): the writer, its escape rounds and the importers handle every `inlines` and `blocks`
//! slot of `kinds` in `node-slots.json`. Each slot is probed with text that needs escapes; each path carries it
//! through or reports a loss for it. A slot added to the schema fails here until it has a sample tree.
//! Ports carve-js `test/node-slot-coverage.test.ts`.

use crate::holds::{Gate, Holds};
use carve::api::{
    Carve, Entry, ImportFormat, ImportOptions, ParseOptions, RenderOptions, Tree, WriteOptions,
    decode_tree, encode_tree, parse,
};
use carve::export::{ExportOptions, to_markdown};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

/// The derived slots no writer spells: an expanded include is written as its directive alone (C2-N-080).
const NOT_WRITTEN: [&str; 1] = ["include.children"];

/// Writer slots held with their tickets.
const WRITER_HELD: Holds = &[];
/// HTML importer slots held with their tickets.
const HTML_HELD: Holds = &[];
/// GFM importer slots held with their tickets.
const GFM_HELD: Holds = &[];

/// Text that needs escapes in Carve, and a plain word that every format spells as itself.
const PROBE: &str = r"`a b` x `c *p* q* :x: \u";
const MARKER: &str = "Zq9marker";
const LOSSES: [&str; 3] = [
    "field-unspellable",
    "structure-unspellable",
    "writer-refused",
];

/// One `inlines` or `blocks` slot of a node type; `path` is dotted, as in `node-slots.json`.
struct Slot {
    node_type: String,
    path: String,
    blocks: bool,
}

impl Slot {
    fn key(&self) -> String {
        format!("{}.{}", self.node_type, self.path)
    }
}

/// A tree without positions and the JSON pointer of the node whose slot is probed.
struct Sample {
    tree: Value,
    pointer: String,
}

fn spec_file(relative: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    deep(&std::fs::read_to_string(&path).unwrap())
}

fn clause_cases() -> Value {
    deep(include_str!(concat!(env!("OUT_DIR"), "/clause_cases.json")))
}

fn deep(text: &str) -> Value {
    let mut de = serde_json::Deserializer::from_str(text);
    de.disable_recursion_limit();
    serde::Deserialize::deserialize(&mut de).unwrap()
}

fn slot_list() -> Vec<Slot> {
    let data = spec_file("spec-data/node-slots.json");
    let mut slots = Vec::new();
    for (node_type, paths) in data["kinds"].as_object().unwrap() {
        for (path, entry) in paths.as_object().unwrap() {
            let kind = entry["kind"].as_str().unwrap();
            if kind == "inlines" || kind == "blocks" {
                slots.push(Slot {
                    node_type: node_type.clone(),
                    path: path.clone(),
                    blocks: kind == "blocks",
                });
            }
        }
    }
    slots
}

fn without_positions(value: &Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.iter().map(without_positions).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .filter(|(key, _)| *key != "pos" && *key != "segments")
                .map(|(key, field)| (key.clone(), without_positions(field)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn field_at<'a>(node: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(node, |value, key| value.get(key))
}

fn set_field(node: &mut Value, path: &str, content: Value) {
    let (owner, last) = match path.rsplit_once('.') {
        Some((head, last)) => (
            head.split('.')
                .try_fold(node, |value, key| value.get_mut(key)),
            last,
        ),
        None => (Some(node), path),
    };
    if let Some(Value::Object(map)) = owner {
        map.insert(last.to_string(), content);
    }
}

fn collect_documents(value: &Value, found: &mut Vec<Value>) {
    match value {
        Value::Array(items) => items.iter().for_each(|item| collect_documents(item, found)),
        Value::Object(map) => {
            if map.get("type").and_then(Value::as_str) == Some("document")
                && map.get("children").is_some_and(Value::is_array)
            {
                found.push(value.clone());
            } else {
                map.values()
                    .for_each(|field| collect_documents(field, found));
            }
        }
        _ => {}
    }
}

fn json_files(directory: &str) -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(directory);
    let mut names: Vec<String> = std::fs::read_dir(root)
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| Path::new(name).extension().is_some_and(|ext| ext == "json"))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| format!("{directory}/{name}"))
        .collect()
}

/// The document trees of the pinned corpus.
fn pinned_trees() -> Vec<Value> {
    let mut found = Vec::new();
    for directory in ["spec-trees", "spec-conformance"] {
        for file in json_files(directory)
            .into_iter()
            .filter(|file| file != "spec-conformance/clause-cases.json")
        {
            collect_documents(&spec_file(&file), &mut found);
        }
    }
    collect_documents(&clause_cases(), &mut found);
    found
}

/// The inputs of every example and clause case, parsed on demand.
fn case_inputs() -> Vec<String> {
    let mut inputs = Vec::new();
    for (data, list) in [
        (spec_file("spec-conformance/examples.json"), "examples"),
        (clause_cases(), "cases"),
    ] {
        let entries = data[list].as_array().cloned().unwrap_or_default();
        inputs.extend(
            entries
                .iter()
                .filter_map(|entry| entry["input"].as_str().map(str::to_string)),
        );
    }
    inputs
}

fn as_json(tree: &Tree) -> Value {
    let encoded = encode_tree(tree);
    let mut de = serde_json::Deserializer::from_str(&encoded);
    de.disable_recursion_limit();
    serde::Deserialize::deserialize(&mut de).unwrap()
}

fn as_tree(json: &Value) -> Option<Tree> {
    decode_tree(&json.to_string(), &carve::api::TreeReadOptions::default()).ok()
}

fn usable(tree: &Value) -> bool {
    as_tree(tree).is_some_and(|tree| {
        Carve::new()
            .write_with_diagnostics(&tree, &WriteOptions::default())
            .is_ok()
    })
}

/// The first node of each slot's type, in a usable tree, whose slot is not empty.
struct Harvest<'s> {
    by_type: BTreeMap<&'s str, Vec<&'s Slot>>,
    samples: BTreeMap<String, Sample>,
}

impl<'s> Harvest<'s> {
    fn new(slots: &'s [Slot]) -> Self {
        let mut by_type: BTreeMap<&str, Vec<&Slot>> = BTreeMap::new();
        for slot in slots {
            by_type.entry(&slot.node_type).or_default().push(slot);
        }
        Self {
            by_type,
            samples: BTreeMap::new(),
        }
    }

    fn take(&mut self, raw: &Value) {
        let tree = without_positions(raw);
        let mut checked = None;
        self.visit(&tree, &tree, "", &mut checked);
    }

    fn visit(&mut self, tree: &Value, value: &Value, at: &str, checked: &mut Option<bool>) {
        match value {
            Value::Array(items) => {
                for (index, item) in items.iter().enumerate() {
                    self.visit(tree, item, &format!("{at}/{index}"), checked);
                }
            }
            Value::Object(map) => {
                // The key of a collapsed or shortcut reference is its content, so a probe there changes the key too.
                if matches!(
                    map.get("refForm").and_then(Value::as_str),
                    Some("collapsed" | "shortcut")
                ) {
                    return;
                }
                self.sample_node(tree, value, at, checked);
                for (field, child) in map {
                    let step = field.replace('~', "~0").replace('/', "~1");
                    self.visit(tree, child, &format!("{at}/{step}"), checked);
                }
            }
            _ => {}
        }
    }

    fn sample_node(&mut self, tree: &Value, node: &Value, at: &str, checked: &mut Option<bool>) {
        let node_type = node.get("type").and_then(Value::as_str).unwrap_or("");
        for slot in self.by_type.get(node_type).cloned().unwrap_or_default() {
            let filled = field_at(node, &slot.path)
                .and_then(Value::as_array)
                .is_some_and(|items| !items.is_empty());
            if !filled || self.samples.contains_key(&slot.key()) {
                continue;
            }
            if *checked.get_or_insert_with(|| usable(tree)) {
                let sample = Sample {
                    tree: tree.clone(),
                    pointer: at.to_string(),
                };
                self.samples.insert(slot.key(), sample);
            }
        }
    }
}

fn harvest(slots: &[Slot]) -> BTreeMap<String, Sample> {
    let mut harvest = Harvest::new(slots);
    for tree in pinned_trees() {
        harvest.take(&tree);
    }
    let mut options = ParseOptions::default();
    options.positions = false;
    for input in case_inputs() {
        if harvest.samples.len() == slots.len() {
            break;
        }
        if let Ok(tree) = parse(input.as_str(), &options) {
            harvest.take(&as_json(&tree));
        }
    }
    harvest.samples
}

/// The sample with `text` as the only content of the slot.
fn probed(slot: &Slot, sample: &Sample, text: &str) -> Tree {
    let mut tree = sample.tree.clone();
    let node = tree.pointer_mut(&sample.pointer).unwrap();
    let leaf = serde_json::json!({ "type": "text", "value": text });
    let content = if slot.blocks {
        serde_json::json!([{ "type": "paragraph", "children": [leaf] }])
    } else {
        serde_json::json!([leaf])
    };
    set_field(node, &slot.path, content);
    // C2-X-027: a source record is written in place of the slots, so the slots are probed without it (C2-X-028).
    if slot.node_type.ends_with("_extension")
        && let Value::Object(map) = node
    {
        map.remove("source");
    }
    as_tree(&tree).unwrap()
}

fn text_of(value: &Value) -> String {
    match value {
        Value::Array(items) => items.iter().map(text_of).collect(),
        Value::Object(map) if map.get("type").and_then(Value::as_str) == Some("text") => map
            .get("value")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        Value::Object(map) => map
            .iter()
            .filter(|(key, _)| *key != "pos")
            .map(|(_, field)| text_of(field))
            .collect(),
        _ => String::new(),
    }
}

/// A loss reported for the probed node, a node inside it or a node that holds it.
fn lost_at(diagnostics: &[Entry], pointer: &str) -> bool {
    diagnostics.iter().any(|entry| {
        if !LOSSES.contains(&entry.code.as_str()) && entry.channel != "render-loss" {
            return false;
        }
        let path = entry.path.as_deref().unwrap_or("");
        path.is_empty()
            || path == pointer
            || path.starts_with(&format!("{pointer}/"))
            || pointer.starts_with(&format!("{path}/"))
    })
}

fn written(tree: &Tree) -> (String, Vec<Entry>) {
    let out = Carve::new()
        .write_with_diagnostics(tree, &WriteOptions::default())
        .unwrap();
    (out.source, out.diagnostics)
}

fn paragraph_spelling() -> String {
    let tree = as_tree(&serde_json::json!({
        "type": "document",
        "astVersion": "3.0",
        "children": [{ "type": "paragraph", "children": [{ "type": "text", "value": PROBE }] }],
    }))
    .unwrap();
    written(&tree).0.trim_end().to_string()
}

/// The writer and its escape rounds (C2-W-088) carry the probe or report its loss.
fn writer_carries(slot: &Slot, sample: &Sample, spelling: &str) -> Result<(), String> {
    let (source, diagnostics) = written(&probed(slot, sample, PROBE));
    let reparsed =
        parse(source.as_str(), &ParseOptions::default()).map_err(|e| format!("{e:?}"))?;
    let carried = text_of(&as_json(&reparsed)).contains(PROBE);
    let lost = lost_at(&diagnostics, &sample.pointer);
    if !carried && !lost {
        return Err(format!("probe neither carried nor reported:\n{source}"));
    }
    // C2-W-088: every potential opener of a reported kind takes its backslash, in any leaf block as in a paragraph.
    if carried && !lost && !source.contains(spelling) {
        return Err(format!("probe not escaped as in a paragraph:\n{source}"));
    }
    Ok(())
}

fn imported_carries(input: &str, from: ImportFormat) -> bool {
    let mut options = ImportOptions::default();
    options.from = from;
    let imported = Carve::new().import_document(input, &options).unwrap();
    text_of(&as_json(&imported.tree)).contains(MARKER)
        || imported
            .diagnostics
            .iter()
            .any(|entry| entry.channel == "render-loss")
}

/// The HTML importer carries the marker from the rendered HTML, or reports its loss.
fn html_carries(slot: &Slot, sample: &Sample) -> Result<(), String> {
    let html = carve::api::render_tree(&probed(slot, sample, MARKER), &RenderOptions::default())
        .map_err(|e| format!("{e:?}"))?;
    if !html.contains(MARKER) || imported_carries(&html, ImportFormat::Html) {
        return Ok(());
    }
    Err(format!("marker neither carried nor reported:\n{html}"))
}

/// The GFM importer carries the marker from the Markdown export, or reports its loss.
fn gfm_carries(slot: &Slot, sample: &Sample) -> Result<(), String> {
    let markdown = to_markdown(&probed(slot, sample, MARKER), &ExportOptions::default())
        .map_err(|e| format!("{e:?}"))?
        .output;
    if !markdown.contains(MARKER) || imported_carries(&markdown, ImportFormat::Gfm) {
        return Ok(());
    }
    Err(format!("marker neither carried nor reported:\n{markdown}"))
}

#[test]
fn node_slot_kinds_are_covered() {
    let slots = slot_list();
    let samples = harvest(&slots);
    assert!(slots.len() > 40, "{} slots", slots.len());
    let missing: Vec<String> = slots
        .iter()
        .map(Slot::key)
        .filter(|key| !samples.contains_key(key))
        .collect();
    assert!(missing.is_empty(), "no sample tree for {missing:?}");
    let spelling = paragraph_spelling();
    let mut writer = Gate::new("C2-A-026 writer", WRITER_HELD);
    let mut html = Gate::new("C2-A-026 HTML import", HTML_HELD);
    let mut gfm = Gate::new("C2-A-026 GFM import", GFM_HELD);
    for slot in &slots {
        let key = slot.key();
        let sample = &samples[&key];
        if !NOT_WRITTEN.contains(&key.as_str()) {
            let result = writer_carries(slot, sample, &spelling);
            writer.check(&key, result.is_ok(), || result.unwrap_err());
        }
        let result = html_carries(slot, sample);
        html.check(&key, result.is_ok(), || result.unwrap_err());
        let result = gfm_carries(slot, sample);
        gfm.check(&key, result.is_ok(), || result.unwrap_err());
    }
    writer.finish();
    html.finish();
    gfm.finish();
}
