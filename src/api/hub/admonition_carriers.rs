//! Rebuild 0.1 GFM admonition carriers at their HTML host (carve#7217).

use super::Sink;
use crate::import::ParseResult;
use crate::import::dom::{Dom, Id, Kind, NodeData};
use crate::import::value::Value;
use std::collections::HashMap;

const SLOT: &str = "data-carve-gfm-carrier";
static ESCAPED: std::sync::OnceLock<Option<regex::Regex>> = std::sync::OnceLock::new();

#[derive(Clone)]
struct Marker {
    payload: String,
    width: usize,
    closer: bool,
}

struct Frame {
    marker: Marker,
    fields: Value,
    children: Vec<Id>,
}

/// The single-line raw HTML block a placeholder comment stands for, without its surrounding blanks.
pub(super) fn raw_source<'a>(dom: &Dom, id: Id, sink: &'a Sink) -> Option<&'a str> {
    let Kind::Comment(text) = &dom.node(id).kind else {
        return None;
    };
    let index = text.strip_prefix(&sink.marker)?.parse::<usize>().ok()?;
    let (format, source) = sink.raw.get(index)?;
    if format != "html" {
        return None;
    }
    let source = source
        .trim_end_matches(['\r', '\n'])
        .trim_matches([' ', '\t']);
    (!source.contains(['\r', '\n'])).then_some(source)
}

pub(super) fn payload(dom: &Dom, id: Id, sink: &Sink) -> Option<String> {
    let source = raw_source(dom, id, sink)?;
    let source = source.strip_prefix("<!-- carve: ")?.strip_suffix(" -->")?;
    if !source.contains("--\\") {
        return Some(source.to_owned());
    }
    let escaped = ESCAPED
        .get_or_init(|| regex::Regex::new(r"--(\\*)\\>").ok())
        .as_ref()?;
    Some(escaped.replace_all(source, "--${1}>").into_owned())
}

fn marker(dom: &Dom, id: Id, sink: &Sink) -> Option<Marker> {
    let payload = payload(dom, id, sink)?;
    let width = payload.bytes().take_while(|b| *b == b':').count();
    if width < 3 {
        return None;
    }
    let tail = &payload[width..];
    if !tail.is_empty() && !tail.starts_with(' ') {
        return None;
    }
    let closer = tail.is_empty();
    Some(Marker {
        payload,
        width,
        closer,
    })
}

fn strip_positions(value: &mut Value) {
    match value {
        Value::Array(children) => children.iter_mut().for_each(strip_positions),
        Value::Object(map) => {
            map.remove("pos");
            for child in map.values_mut() {
                strip_positions(child);
            }
        }
        _ => {}
    }
}

fn parsed_fields(marker: &Marker, preludes: &[String]) -> Option<Value> {
    let mut source = String::new();
    for prelude in preludes {
        source.push_str(prelude);
        source.push('\n');
    }
    source.push_str(&marker.payload);
    source.push_str("\n%%\n");
    source.push_str(&":".repeat(marker.width));
    source.push('\n');
    let tree = crate::api::parse(source.as_str(), &crate::options::ParseOptions::default()).ok()?;
    let mut value = Value::from(tree.value().ok()?);
    let children = value.get_mut("children")?.as_array_mut()?;
    if children.len() != 1 || children.first()?.get("type")?.as_str()? != "admonition" {
        return None;
    }
    let mut fields = children.remove(0);
    strip_positions(&mut fields);
    Some(fields)
}

fn openers(dom: &Dom, siblings: &[Id], sink: &Sink) -> Option<HashMap<Id, (Marker, Value)>> {
    let mut opened = Vec::<usize>::new();
    let mut out = HashMap::new();
    for &id in siblings {
        let Some(found) = marker(dom, id, sink) else {
            continue;
        };
        if found.closer {
            if let Some(top) = opened.last() {
                if *top != found.width {
                    return None;
                }
                opened.pop();
            }
        } else if let Some(fields) = parsed_fields(&found, &[]) {
            if opened.last().is_some_and(|top| found.width <= *top) {
                return None;
            }
            opened.push(found.width);
            out.insert(id, (found, fields));
        }
    }
    opened.is_empty().then_some(out)
}

pub(super) fn prelude_gap(dom: &Dom, id: Id) -> bool {
    let Kind::Text(text) = &dom.node(id).kind else {
        return false;
    };
    matches!(text.trim_matches([' ', '\t']), "" | "\n" | "\r" | "\r\n")
}

pub(super) fn attribute_carrier(carried: &str) -> bool {
    carried
        .strip_prefix('{')
        .and_then(|inner| inner.strip_suffix('}'))
        .is_some_and(|inner| !inner.contains(['{', '}', '\r', '\n']))
}

fn take_preludes(
    dom: &mut Dom,
    siblings: &mut Vec<Id>,
    marker: &Marker,
    sink: &Sink,
) -> Option<Value> {
    let mut at = siblings.len();
    let mut preludes = Vec::new();
    while at > 0 {
        let id = *siblings.get(at - 1)?;
        if prelude_gap(dom, id) {
            at -= 1;
            continue;
        }
        let Some(carried) = payload(dom, id, sink) else {
            break;
        };
        if !attribute_carrier(&carried) {
            break;
        }
        preludes.push(carried);
        at -= 1;
    }
    if preludes.is_empty() {
        return None;
    }
    preludes.reverse();
    let fields = parsed_fields(marker, &preludes)?;
    fields.get("attrs")?;
    for &id in siblings.get(at..)? {
        dom.set_parent(id, None);
    }
    siblings.truncate(at);
    Some(fields)
}

fn append(frame: &mut [Frame], result: &mut Vec<Id>, id: Id) {
    if let Some(top) = frame.last_mut() {
        top.children.push(id);
    } else {
        result.push(id);
    }
}

fn pair_siblings(dom: &mut Dom, parent: Id, sink: &mut Sink) {
    let siblings = dom.children(parent).to_vec();
    let Some(mut available) = openers(dom, &siblings, sink) else {
        return;
    };
    if available.is_empty() {
        return;
    }
    let mut result = Vec::with_capacity(siblings.len());
    let mut frames = Vec::<Frame>::new();
    for id in siblings {
        let found = marker(dom, id, sink);
        if let Some((marker, mut fields)) = available.remove(&id) {
            if let Some(prelude) = take_preludes(
                dom,
                if let Some(top) = frames.last_mut() {
                    &mut top.children
                } else {
                    &mut result
                },
                &marker,
                sink,
            ) {
                fields = prelude;
            }
            frames.push(Frame {
                marker,
                fields,
                children: Vec::new(),
            });
        } else if found.as_ref().is_some_and(|m| {
            m.closer && frames.last().is_some_and(|top| top.marker.width == m.width)
        }) {
            let Some(frame) = frames.pop() else {
                append(&mut frames, &mut result, id);
                continue;
            };
            let key = format!("{}{}", sink.carrier_token, sink.carrier_admonitions.len());
            let kind = frame
                .fields
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("note");
            let aside = dom.push(NodeData {
                kind: Kind::Element {
                    name: html5ever::local_name!("aside"),
                    html: true,
                    attrs: vec![
                        ("class".into(), format!("admonition {kind}")),
                        (SLOT.into(), key.clone()),
                    ],
                },
                children: frame.children,
                parent: Some(parent),
                content: None,
                span: None,
                close_tag: None,
                merged_tag_end: None,
            });
            for child in dom.children(aside).to_vec() {
                dom.set_parent(child, Some(aside));
            }
            sink.carrier_admonitions.insert(key, frame.fields);
            append(&mut frames, &mut result, aside);
        } else {
            append(&mut frames, &mut result, id);
        }
    }
    for &id in &result {
        dom.set_parent(id, Some(parent));
    }
    dom.set_children(parent, result);
}

pub(super) fn prepare(parsed: &mut ParseResult, input: &str, sink: &mut Sink) {
    sink.carrier_token = "CARVECARRIER".into();
    while input.contains(&sink.carrier_token) {
        sink.carrier_token.push('X');
    }
    let dom = parsed.dom_mut();
    let original = dom.nodes.len();
    for parent in 0..original {
        if !dom.children(parent).is_empty() {
            pair_siblings(dom, parent, sink);
        }
    }
    let root = parsed.dom_mut().root;
    parsed.depth = parsed.dom_mut().depth(root);
}

fn drop_fallbacks(node: &mut Value, saved: &Value) {
    let mut remaining =
        usize::from(saved.get("title").is_some()) + usize::from(saved.get("groupLabel").is_some());
    let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) else {
        return;
    };
    while remaining > 0 {
        let Some(first) = children.first_mut() else {
            return;
        };
        if first.get("type").and_then(Value::as_str) != Some("paragraph") {
            return;
        }
        let Some(inline) = first.get_mut("children").and_then(Value::as_array_mut) else {
            return;
        };
        if inline
            .first()
            .and_then(|n| n.get("type"))
            .and_then(Value::as_str)
            != Some("strong")
        {
            return;
        }
        if inline.len() == 1 {
            children.remove(0);
        } else if matches!(
            inline
                .get(1)
                .and_then(|n| n.get("type"))
                .and_then(Value::as_str),
            Some("soft_break" | "hard_break")
        ) {
            inline.drain(..2);
        } else {
            return;
        }
        remaining -= 1;
    }
}

fn restore_node(node: &mut Value, sink: &Sink) {
    if node.get("type").and_then(Value::as_str) == Some("admonition") {
        let key = node
            .get("attrs")
            .and_then(|v| v.get("keyValues"))
            .and_then(Value::as_array)
            .and_then(|pairs| {
                pairs.iter().find_map(|pair| {
                    let cells = pair.as_array()?;
                    (cells.first()?.as_str()? == SLOT)
                        .then(|| cells.get(1)?.as_str())
                        .flatten()
                })
            });
        if let Some(saved) = key.and_then(|key| sink.carrier_admonitions.get(key)) {
            drop_fallbacks(node, saved);
            if let Some(map) = node.as_object_mut() {
                for field in ["kind", "title", "groupLabel", "attrs"] {
                    map.remove(field);
                    if let Some(value) = saved.get(field) {
                        map.insert(field.into(), value.clone());
                    }
                }
            }
        }
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        restore_fields(children, sink);
    }
}

pub(super) fn restore_fields(nodes: &mut [Value], sink: &Sink) {
    for node in nodes {
        restore_node(node, sink);
    }
}
