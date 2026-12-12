//! Rebuild 0.1 GFM definition-list carriers at their HTML host (carve#7260).

use super::Sink;
use super::admonition_carriers::{attribute_carrier, payload, prelude_gap, raw_source};
use crate::import::ParseResult;
use crate::import::dom::{Dom, Id, Kind, NodeData};
use crate::import::value::Value;

const SLOT: &str = "data-carve-gfm-list";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Term,
    Description,
    Closer,
}

#[derive(Clone, Copy)]
struct Marker {
    depth: usize,
    role: Role,
}

struct OpenList {
    list: Id,
    description: Option<Id>,
}

/// CARVE-P11-063: depth 2 and deeper follows `carve:` directly; only definition-list markers carry one.
fn marker(dom: &Dom, id: Id, sink: &Sink) -> Option<Marker> {
    let source = raw_source(dom, id, sink)?;
    let body = source.strip_prefix("<!-- carve:")?.strip_suffix(" -->")?;
    let digits = body.bytes().take_while(u8::is_ascii_digit).count();
    let (number, rest) = body.split_at(digits);
    let depth = match number.as_bytes() {
        [] => 1,
        [b'0' | b'1'] | [b'0', ..] => return None,
        _ => number.parse::<usize>().unwrap_or(usize::MAX),
    };
    let role = if rest.is_empty() {
        Role::Closer
    } else if rest == " :" {
        Role::Description
    } else if rest
        .strip_prefix(" ::")
        .is_some_and(|tail| tail.starts_with([' ', '\t']))
    {
        Role::Term
    } else {
        return None;
    };
    Some(Marker { depth, role })
}

fn blank(dom: &Dom, id: Id) -> bool {
    matches!(&dom.node(id).kind, Kind::Text(text) if text.trim_matches([' ', '\t', '\r', '\n']).is_empty())
}

/// The all-bold paragraph 0.1 writes for a term: its single `strong` holds the term content.
fn fallback_term(dom: &Dom, nodes: &[Id], from: usize) -> Option<(usize, Id)> {
    let at = from
        + nodes
            .get(from..)?
            .iter()
            .take_while(|&&id| blank(dom, id))
            .count();
    let paragraph = *nodes.get(at)?;
    if !dom.is(paragraph, "p") {
        return None;
    }
    let mut inner = dom
        .children(paragraph)
        .iter()
        .copied()
        .filter(|&child| !blank(dom, child));
    let strong = inner.next()?;
    (inner.next().is_none() && dom.is(strong, "strong")).then_some((at, strong))
}

/// A term continues the list at its depth or opens one inside the description one level up.
fn open_term(lists: &mut Vec<bool>, depth: usize) -> bool {
    if depth == lists.len() {
        if let Some(last) = lists.last_mut() {
            *last = false;
        }
        true
    } else if depth == lists.len() + 1 && (depth == 1 || lists.last() == Some(&true)) {
        lists.push(false);
        true
    } else {
        false
    }
}

/// A description or closer belongs to the innermost open list.
fn describe_or_close(lists: &mut Vec<bool>, seen: Marker) -> bool {
    if seen.depth != lists.len() {
        return false;
    }
    if seen.role == Role::Description {
        if let Some(last) = lists.last_mut() {
            *last = true;
        }
    } else {
        lists.pop();
    }
    true
}

/// carrierDepthsPair in 0.1.17: a nested list opens only inside a description of the list one level up. A block
/// between a term's fallback and the next marker has no slot in the list, so the set is not one 0.1 wrote.
fn balanced(dom: &Dom, nodes: &[Id], sink: &Sink) -> bool {
    let mut lists = Vec::new();
    let mut found = false;
    let mut after_term = false;
    let mut at = 0;
    while let Some(&id) = nodes.get(at) {
        if let Some(seen) = marker(dom, id, sink) {
            found = true;
            after_term = seen.role == Role::Term;
            if seen.role == Role::Term {
                let Some((fallback, _)) = fallback_term(dom, nodes, at + 1) else {
                    return false;
                };
                if !open_term(&mut lists, seen.depth) {
                    return false;
                }
                at = fallback;
            } else if !describe_or_close(&mut lists, seen) {
                return false;
            }
        } else if after_term && !blank(dom, id) {
            return false;
        }
        at += 1;
    }
    found && lists.is_empty()
}

fn create(dom: &mut Dom, name: &str) -> Id {
    dom.push(NodeData {
        kind: Kind::Element {
            name: name.into(),
            html: true,
            attrs: Vec::new(),
        },
        children: Vec::new(),
        parent: None,
        content: None,
        span: None,
        close_tag: None,
        merged_tag_end: None,
    })
}

fn adopt(dom: &mut Dom, parent: Id, child: Id) {
    dom.set_parent(child, Some(parent));
    if let Some(node) = dom.nodes.get_mut(parent) {
        node.children.push(child);
    }
}

fn term(dom: &mut Dom, list: Id, strong: Id) {
    let dt = create(dom, "dt");
    for child in dom.children(strong).to_vec() {
        adopt(dom, dt, child);
    }
    dom.set_children(strong, Vec::new());
    adopt(dom, list, dt);
}

fn strip_positions(value: &mut Value) {
    match value {
        Value::Array(children) => children.iter_mut().for_each(strip_positions),
        Value::Object(map) => {
            map.remove("pos");
            map.values_mut().for_each(strip_positions);
        }
        _ => {}
    }
}

fn prelude_attrs(preludes: &[String]) -> Option<Value> {
    let source = format!("{}\n:: t\n: d\n", preludes.join("\n"));
    let tree = crate::api::parse(source.as_str(), &crate::options::ParseOptions::default()).ok()?;
    let mut value = Value::from(tree.value().ok()?);
    let first = value.get_mut("children")?.as_array_mut()?.first_mut()?;
    if first.get("type")?.as_str()? != "definition_list" {
        return None;
    }
    let mut attrs = first.get("attrs")?.clone();
    strip_positions(&mut attrs);
    Some(attrs)
}

/// Attribute carrier lines immediately before a list's first term travel with that list, as 0.1 read them.
fn take_preludes(dom: &mut Dom, siblings: &mut Vec<Id>, list: Id, sink: &mut Sink) {
    let mut at = siblings.len();
    let mut preludes = Vec::new();
    while let Some(&id) = at.checked_sub(1).and_then(|last| siblings.get(last)) {
        if !prelude_gap(dom, id) {
            match payload(dom, id, sink) {
                Some(carried) if attribute_carrier(&carried) => preludes.push(carried),
                _ => break,
            }
        }
        at -= 1;
    }
    if preludes.is_empty() {
        return;
    }
    preludes.reverse();
    let Some(attrs) = prelude_attrs(&preludes) else {
        return;
    };
    for id in siblings.split_off(at) {
        dom.set_parent(id, None);
    }
    let key = format!(
        "{}{}",
        sink.carrier_list_token,
        sink.carrier_list_attrs.len()
    );
    sink.carrier_list_attrs.insert(key.clone(), attrs);
    if let Some(NodeData {
        kind: Kind::Element { attrs, .. },
        ..
    }) = dom.nodes.get_mut(list)
    {
        attrs.push((SLOT.into(), key));
    }
}

fn append(dom: &mut Dom, open: &[OpenList], result: &mut Vec<Id>, id: Id) {
    match open.last() {
        None => result.push(id),
        Some(OpenList {
            description: Some(dd),
            ..
        }) => adopt(dom, *dd, id),
        Some(_) => dom.set_parent(id, None),
    }
}

/// Rebuild one host's definition lists from balanced 0.1 roundtrip markers; an unbalanced set stays comments.
fn pair_siblings(dom: &mut Dom, parent: Id, sink: &mut Sink) {
    let nodes = dom.children(parent).to_vec();
    if !balanced(dom, &nodes, sink) {
        return;
    }
    let mut result = Vec::with_capacity(nodes.len());
    let mut open = Vec::<OpenList>::new();
    let mut at = 0;
    while let Some(&id) = nodes.get(at) {
        at += 1;
        let Some(seen) = marker(dom, id, sink) else {
            append(dom, &open, &mut result, id);
            continue;
        };
        dom.set_parent(id, None);
        match seen.role {
            Role::Closer => {
                open.pop();
            }
            Role::Description => {
                let dd = create(dom, "dd");
                if let Some(top) = open.last_mut() {
                    adopt(dom, top.list, dd);
                    top.description = Some(dd);
                }
            }
            Role::Term => {
                if seen.depth > open.len() {
                    let list = create(dom, "dl");
                    match open.last().and_then(|top| top.description) {
                        Some(dd) => {
                            let mut held = dom.children(dd).to_vec();
                            take_preludes(dom, &mut held, list, sink);
                            dom.set_children(dd, held);
                        }
                        None => take_preludes(dom, &mut result, list, sink),
                    }
                    append(dom, &open, &mut result, list);
                    open.push(OpenList {
                        list,
                        description: None,
                    });
                }
                let Some((fallback, strong)) = fallback_term(dom, &nodes, at) else {
                    continue;
                };
                for &skipped in nodes.get(at..=fallback).unwrap_or_default() {
                    dom.set_parent(skipped, None);
                }
                if let Some(top) = open.last_mut() {
                    top.description = None;
                    term(dom, top.list, strong);
                }
                at = fallback + 1;
            }
        }
    }
    for &id in &result {
        dom.set_parent(id, Some(parent));
    }
    dom.set_children(parent, result);
}

pub(super) fn prepare(parsed: &mut ParseResult, input: &str, sink: &mut Sink) {
    sink.carrier_list_token = "CARVELIST".into();
    while input.contains(&sink.carrier_list_token) {
        sink.carrier_list_token.push('X');
    }
    let dom = parsed.dom_mut();
    let original = dom.nodes.len();
    for parent in 0..original {
        if !dom.children(parent).is_empty() {
            pair_siblings(dom, parent, sink);
        }
    }
}

fn slot_key(node: &Value) -> Option<&str> {
    node.get("attrs")?
        .get("keyValues")?
        .as_array()?
        .iter()
        .find_map(|pair| {
            let cells = pair.as_array()?;
            (cells.first()?.as_str()? == SLOT)
                .then(|| cells.get(1)?.as_str())
                .flatten()
        })
}

/// Put each carried attribute block back on its list once the HTML bridge has mapped the tree.
pub(super) fn restore_attrs(nodes: &mut [Value], sink: &Sink) {
    for node in nodes {
        restore_node(node, sink);
    }
}

fn restore_node(node: &mut Value, sink: &Sink) {
    match node {
        Value::Array(children) => restore_attrs(children, sink),
        Value::Object(_) => {
            if node.get("type").and_then(Value::as_str) == Some("definition_list") {
                let saved = slot_key(node).and_then(|key| sink.carrier_list_attrs.get(key));
                if let (Some(saved), Some(map)) = (saved.cloned(), node.as_object_mut()) {
                    map.insert("attrs".into(), saved);
                }
            }
            if let Some(map) = node.as_object_mut() {
                map.values_mut().for_each(|child| restore_node(child, sink));
            }
        }
        _ => {}
    }
}
