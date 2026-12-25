//! C2-H-186: a collapsed or shortcut carrier is accepted only if its spelling
//! reads back with the imported key and form.

use super::Cx;
use super::dom::Id;
use super::inline::ty;
use super::keys::{BRACKET_KEY, Inliner, UNSPELLABLE_KEY};
use super::value::{Map, Value};
use crate::chars::fold_label;
use crate::label_keys::unspellable_key;
use std::collections::{HashMap, HashSet};

struct Candidate {
    index: usize,
    id: Id,
    form: String,
    node: serde_json::Value,
}

pub(super) fn strip_carrier_ids(value: &mut Value) {
    match value {
        Value::Array(children) => {
            for child in children {
                strip_carrier_ids(child);
            }
        }
        Value::Object(map) => {
            map.remove("__carrierId");
            map.remove(BRACKET_KEY);
            map.remove(super::ref_attrs::GIVEN);
            for child in map.values_mut() {
                strip_carrier_ids(child);
            }
        }
        _ => {}
    }
}

/// The finished imported tree is the source of the probe. A carrier id is a
/// temporary importer field and is removed before the tree reaches its reader.
/// The copies of a reference split at line ends (carve#7425) share the id, so
/// it gives way to the index of the candidate.
fn collect(value: &mut Value, found: &mut Vec<Candidate>) {
    match value {
        Value::Array(children) => {
            for child in children {
                collect(child, found);
            }
        }
        Value::Object(map) => {
            for child in map.values_mut() {
                collect(child, found);
            }
            if let Some(id) = map
                .get("__carrierId")
                .and_then(Value::as_u64)
                .and_then(|id| Id::try_from(id).ok())
            {
                let mut copy = map.clone();
                copy.remove("__carrierId");
                let mut node = Value::Object(copy);
                strip_carrier_ids(&mut node);
                let node = node.to_json();
                let form = node
                    .get("refForm")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("full")
                    .to_string();
                let index = found.len();
                map.insert("__carrierId".into(), index.into());
                found.push(Candidate {
                    index,
                    id,
                    form,
                    node,
                });
            }
        }
        _ => {}
    }
}

/// A bare text label with no punctuation has the same spelling in a reference.
fn exact_text(children: &[serde_json::Value]) -> Option<&str> {
    let [only] = children else { return None };
    if only.get("type").and_then(serde_json::Value::as_str) != Some("text") {
        return None;
    }
    let text = only.get("value").and_then(serde_json::Value::as_str)?;
    safe_label_text(text).then_some(text)
}

fn safe_label_text(text: &str) -> bool {
    !text.is_empty()
        && !text.starts_with(' ')
        && !text.ends_with(' ')
        && !text.contains("  ")
        && text.chars().all(|c| crate::chars::is_word(c) || c == ' ')
}

/// A single unadorned strong or emphasis node also has an exact spelling.
fn exact_label(children: &[serde_json::Value]) -> Option<String> {
    if let Some(bare) = exact_text(children) {
        return Some(bare.to_string());
    }
    let [only] = children else { return None };
    let mark = match only.get("type").and_then(serde_json::Value::as_str) {
        Some("strong") => '*',
        Some("emphasis") => '/',
        _ => return None,
    };
    if ["attrs", "lang", "dir"]
        .iter()
        .any(|field| only.get(*field).is_some())
    {
        return None;
    }
    let inner = exact_text(only.get("children")?.as_array()?)?;
    Some(format!("{mark}{inner}{mark}"))
}

fn plain_spelling(candidate: &Candidate, defined: &HashSet<String>) -> bool {
    let node = &candidate.node;
    let key = node
        .get("key")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    if ["attrs", "lang", "dir"]
        .iter()
        .any(|field| node.get(*field).is_some())
    {
        return false;
    }
    if candidate.form == "shortcut" && !defined.contains(key) {
        return false;
    }
    let label = if node.get("type").and_then(serde_json::Value::as_str) == Some("image") {
        node.get("alt")
            .and_then(serde_json::Value::as_str)
            .filter(|alt| safe_label_text(alt))
            .map(str::to_string)
    } else {
        node.get("children")
            .and_then(serde_json::Value::as_array)
            .and_then(|children| exact_label(children))
    };
    label.is_some_and(|label| label == key || fold_label(&label) == key)
}

/// C2-H-185: the reference as written, with its own attributes, since an attribute block can make it a span.
fn probe_node(candidate: &Candidate) -> serde_json::Value {
    let node = &candidate.node;
    let mut probe = if node.get("type").and_then(serde_json::Value::as_str) == Some("image") {
        let mut probe = serde_json::json!({"type":"image","key":node.get("key"),
            "namespace":"link","refForm":node.get("refForm")});
        if let (Some(alt), Some(fields)) = (node.get("alt"), probe.as_object_mut()) {
            fields.insert("alt".into(), alt.clone());
        }
        probe
    } else {
        serde_json::json!({"type":"link","children":node.get("children"),"key":node.get("key"),
            "namespace":"link","refForm":node.get("refForm")})
    };
    if let Some(fields) = probe.as_object_mut() {
        for field in ["attrs", "lang", "dir"] {
            if let Some(value) = node.get(field) {
                fields.insert(field.into(), value.clone());
            }
        }
    }
    probe
}

/// One write and parse for all candidates keeps the check linear in the
/// document's size. A failed batch falls back to individual probes.
fn read_back(candidates: &[&Candidate], defined: &HashSet<String>) -> Vec<bool> {
    if candidates.is_empty() {
        return Vec::new();
    }
    let mut children: Vec<serde_json::Value> = candidates.iter().map(|candidate| {
        serde_json::json!({"type":"paragraph","children":[{"type":"text","value":"a "},probe_node(candidate)]})
    }).collect();
    children.extend(defined.iter().map(|key| {
        serde_json::json!({
            "type":"link_reference_definition","key":key,"namespace":"link","href":"/"
        })
    }));
    let probe = serde_json::json!({"type":"document","astVersion":"3.0","children":children});
    let (source, losses) = crate::write::write_value(&probe, &crate::write::Settings::default());
    let Some(parsed) = crate::write::parse_plain(&source) else {
        return fallback(candidates, defined);
    };
    let Some(blocks) = parsed.get("children").and_then(serde_json::Value::as_array) else {
        return fallback(candidates, defined);
    };
    if blocks.len() != children.len() {
        return fallback(candidates, defined);
    }
    let mut lost = HashSet::new();
    for entry in losses
        .iter()
        .filter(|entry| crate::write::has_loss(std::slice::from_ref(entry)))
    {
        let Some(index) = entry
            .path
            .as_deref()
            .and_then(|path| path.split('/').nth(2))
            .and_then(|index| index.parse::<usize>().ok())
        else {
            return fallback(candidates, defined);
        };
        lost.insert(index);
    }
    candidates
        .iter()
        .enumerate()
        .map(|(index, candidate)| {
            let block = blocks.get(index);
            let read = block
                .and_then(|block| block.get("children"))
                .and_then(serde_json::Value::as_array)
                .and_then(|children| children.get(1));
            !lost.contains(&index)
                && block
                    .and_then(|block| block.get("type"))
                    .and_then(serde_json::Value::as_str)
                    == Some("paragraph")
                && read.and_then(|node| node.get("type")) == candidate.node.get("type")
                && read.and_then(|node| node.get("key")) == candidate.node.get("key")
                && read.and_then(|node| node.get("refForm")) == candidate.node.get("refForm")
        })
        .collect()
}

fn fallback(candidates: &[&Candidate], defined: &HashSet<String>) -> Vec<bool> {
    if candidates.len() == 1 {
        return vec![false];
    }
    candidates
        .iter()
        .map(|candidate| {
            read_back(&[*candidate], defined)
                .first()
                .copied()
                .unwrap_or(false)
        })
        .collect()
}

/// Repair by candidate index after the probe; return whether this node is a
/// shortcut image newly made full, so its lone paragraph gets the image role.
fn repair(value: &mut Value, repaired: &HashSet<usize>) -> bool {
    match value {
        Value::Array(children) => {
            for child in children {
                repair(child, repaired);
            }
            false
        }
        Value::Object(map) => {
            let index = map.remove("__carrierId").and_then(|v| v.as_u64());
            let mut image_repaired = false;
            if let Some(children) = map.get_mut("children").and_then(Value::as_array_mut) {
                for child in children.iter_mut() {
                    image_repaired |= repair(child, repaired);
                }
                if image_repaired
                    && super::alt::is_block_image(children)
                    && map.get("role").is_none()
                    && map.get("type").and_then(Value::as_str) == Some("paragraph")
                {
                    map.insert("role".into(), "image".into());
                }
            }
            for (key, child) in map.iter_mut() {
                if key.as_str() != "children" {
                    repair(child, repaired);
                }
            }
            if index
                .and_then(|index| usize::try_from(index).ok())
                .is_some_and(|index| repaired.contains(&index))
            {
                let shortcut_image = map.get("type").and_then(Value::as_str) == Some("image")
                    && map.get("refForm").and_then(Value::as_str) == Some("shortcut");
                map.insert("refForm".into(), "full".into());
                shortcut_image
            } else {
                false
            }
        }
        _ => false,
    }
}

/// Marks a reference for `spell_references`.
pub(crate) fn probe_reference(node: &mut Value) {
    node.set("__carrierId", 0);
}

/// Writes each marked reference in full whose written form does not read back with its key.
pub(crate) fn spell_references(all: &mut [Value], defined: &HashSet<String>) {
    let mut found = Vec::new();
    for node in all.iter_mut() {
        collect(node, &mut found);
    }
    let repaired = unspelled(&found, defined)
        .iter()
        .map(|candidate| candidate.index)
        .collect();
    for node in all.iter_mut() {
        repair(node, &repaired);
    }
}

fn unspelled<'a>(found: &'a [Candidate], defined: &HashSet<String>) -> Vec<&'a Candidate> {
    let tested: Vec<&Candidate> = found
        .iter()
        .filter(|candidate| !plain_spelling(candidate, defined))
        .collect();
    let spelled = read_back(&tested, defined);
    tested
        .into_iter()
        .zip(spelled)
        .filter_map(|(candidate, ok)| (!ok).then_some(candidate))
        .collect()
}

pub(super) fn spell_reference_forms(cx: &mut Cx, all: &mut [Value]) {
    let mut found = Vec::new();
    for node in all.iter_mut() {
        collect(node, &mut found);
    }
    if found.is_empty() {
        return;
    }
    let defined: HashSet<String> = all
        .iter()
        .filter(|node| ty(node) == "link_reference_definition")
        .filter_map(|node| node["key"].as_str().map(str::to_string))
        .collect();
    let mut repaired = HashSet::new();
    let mut reported = HashSet::new();
    let mut inlined = HashMap::new();
    for candidate in unspelled(&found, &defined) {
        let key = candidate
            .node
            .get("key")
            .and_then(serde_json::Value::as_str);
        if key.is_some_and(unspellable_key) {
            inlined.insert(candidate.index, candidate.id);
            if reported.insert(candidate.id) {
                cx.ignored_carrier(candidate.id, "data-carve-ref", UNSPELLABLE_KEY);
            }
            continue;
        }
        repaired.insert(candidate.index);
        if !reported.insert(candidate.id) {
            continue;
        }
        cx.ignored_carrier(
            candidate.id,
            &format!("data-carve-ref-{}", candidate.form),
            &format!(
                "the text does not spell the key as a {} reference",
                candidate.form
            ),
        );
    }
    if !inlined.is_empty() {
        Inliner {
            cx,
            reported: &mut reported,
            pick: |map: &mut Map| {
                let index = map.get("__carrierId")?.as_u64()?;
                inlined.get(&usize::try_from(index).ok()?).copied()
            },
        }
        .run(all);
    }
    for node in all.iter_mut() {
        repair(node, &repaired);
    }
}
