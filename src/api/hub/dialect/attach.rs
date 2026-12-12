//! The DOM pass: each attribute carrier moves its attributes onto the element it attaches to, or
//! stays as text (carve-js `attachAttributes`); then the tree pass turns note carriers into notes.
use super::attrs::{ATTRIBUTES, AttributeCache, ID, NOTE};
use crate::import::dom::{Dom, Id, Kind, NodeData};
use crate::import::value::{Key, Map, Value};
use html5ever::LocalName;
use std::collections::{HashMap, HashSet};

const BLOCKS: &[&str] = &[
    "address",
    "aside",
    "blockquote",
    "details",
    "div",
    "dl",
    "figure",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
    "li",
    "ol",
    "p",
    "pre",
    "section",
    "table",
    "template",
    "ul",
];

struct Attach<'c> {
    cache: &'c mut AttributeCache,
    /// The attribute names each element took from a list; a later list wins over an earlier one.
    listed: HashMap<Id, HashSet<String>>,
}

/// Applies every attribute carrier of the parsed HTML.
pub(crate) fn attach(dom: &mut Dom, cache: &mut AttributeCache) {
    let mut pass = Attach {
        cache,
        listed: HashMap::new(),
    };
    let root = dom.root;
    pass.element(dom, root);
}

fn is_block(dom: &Dom, id: Id) -> bool {
    dom.tag(id).is_some_and(|tag| BLOCKS.contains(&tag))
}

fn new_node(dom: &mut Dom, kind: Kind, parent: Id) -> Id {
    dom.push(NodeData {
        kind,
        children: Vec::new(),
        parent: Some(parent),
        content: None,
        span: None,
        close_tag: None,
        merged_tag_end: None,
    })
}

fn paragraph(dom: &mut Dom, parent: Id) -> Id {
    let kind = Kind::Element {
        name: LocalName::from("p"),
        html: true,
        attrs: Vec::new(),
    };
    new_node(dom, kind, parent)
}

fn text_paragraph(dom: &mut Dom, value: &str, parent: Id) -> Id {
    let p = paragraph(dom, parent);
    let text = new_node(dom, Kind::Text(value.to_string()), p);
    dom.set_children(p, vec![text]);
    p
}

impl Attach<'_> {
    fn element(&mut self, dom: &mut Dom, parent: Id) {
        for child in dom.children(parent).to_vec() {
            if dom.is_element(child) {
                self.element(dom, child);
            }
        }
        if !dom.children(parent).iter().any(|&c| dom.has(c, ATTRIBUTES)) {
            return;
        }
        let mut nodes = dom.children(parent).to_vec();
        let mut out = Vec::new();
        let mut at = 0;
        while let Some(&node) = nodes.get(at) {
            let Some(payload) = dom.attr(node, ATTRIBUTES).map(str::to_string) else {
                out.push(node);
                at += 1;
                continue;
            };
            let block = dom.is(node, "div");
            let target = if block {
                block_target(dom, &mut nodes, at, parent)
            } else {
                inline_target(dom, &nodes, at)
            };
            match (target, self.cache.get(&payload)) {
                (Some(target), Some(attrs)) => self.merge(dom, target, attrs),
                _ if block => out.push(text_paragraph(dom, &payload, parent)),
                _ => out.push(new_node(dom, Kind::Text(payload), parent)),
            }
            at += 1;
        }
        dom.set_children(parent, out);
    }

    fn merge(&mut self, dom: &mut Dom, target: Id, attrs: Vec<(String, String)>) {
        let call = dom.is(target, "a") && dom.has(target, "data-footnote-ref");
        let listed = self.listed.entry(target).or_default();
        if listed.is_empty() {
            // The attributes of a list never make an element note markup (carve#7561).
            dom.settled
                .insert(target, call || dom.is(target, "section"));
        }
        let Some(NodeData {
            kind: Kind::Element { attrs: own, .. },
            ..
        }) = dom.nodes.get_mut(target)
        else {
            return;
        };
        for (name, value) in attrs {
            let name = if call && name == "id" {
                ID.to_string()
            } else {
                name
            };
            match own.iter_mut().find(|(n, _)| *n == name) {
                None => own.push((name.clone(), value)),
                Some((_, existing)) if name == "class" => {
                    *existing = format!("{existing} {value}").trim().to_string();
                }
                // The element's own destination, text or title wins over a list, as in Carve.
                Some((_, existing)) if listed.contains(&name) => *existing = value,
                Some(_) => {}
            }
            listed.insert(name);
        }
    }
}

/// The block after a line carrier; a tight item's bare inline run becomes its paragraph.
fn block_target(dom: &mut Dom, nodes: &mut Vec<Id>, at: usize, parent: Id) -> Option<Id> {
    for (index, &node) in nodes.iter().enumerate().skip(at + 1) {
        if dom.has(node, ATTRIBUTES) || dom.is_text(node) && dom.text(node).trim().is_empty() {
            continue;
        }
        if is_block(dom, node) {
            return Some(node);
        }
        let end = nodes
            .iter()
            .skip(index)
            .position(|&n| is_block(dom, n))
            .map_or(nodes.len(), |run| index + run);
        let p = paragraph(dom, parent);
        let run: Vec<Id> = nodes.splice(index..end, [p]).collect();
        for &child in &run {
            dom.set_parent(child, Some(p));
        }
        dom.set_children(p, run);
        let mut attach = Attach {
            cache: &mut AttributeCache::default(),
            listed: HashMap::new(),
        };
        attach.element(dom, p);
        return Some(p);
    }
    None
}

/// The element before an inline carrier; GFM writes a note call as `<sup><a>`, and the list goes on the `<a>`.
fn inline_target(dom: &Dom, nodes: &[Id], at: usize) -> Option<Id> {
    let node = nodes
        .iter()
        .take(at)
        .rev()
        .copied()
        .find(|&n| !dom.has(n, ATTRIBUTES))?;
    if !dom.is_element(node) {
        return None;
    }
    let children = dom.children(node);
    match children {
        [only]
            if dom.is(node, "sup") && dom.is(*only, "a") && dom.has(*only, "data-footnote-ref") =>
        {
            Some(*only)
        }
        _ => Some(node),
    }
}

/// Each note carrier becomes an `inline_footnote`, and a carried note-call id returns to its node.
pub(crate) fn restore_tree(nodes: &mut [Value]) {
    for node in nodes.iter_mut() {
        if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
            restore_tree(children);
        }
        restore_id(node);
        if let Some(note) = note_of(node) {
            *node = note;
        }
    }
}

fn take_key_value(node: &mut Value, key: &str) -> Option<String> {
    let attrs = node.get_mut("attrs")?.as_object_mut()?;
    let pairs = attrs.get_mut("keyValues")?.as_array_mut()?;
    let at = pairs
        .iter()
        .position(|pair| pair.get(0).and_then(Value::as_str) == Some(key))?;
    let pair = pairs.remove(at);
    if pairs.is_empty() {
        attrs.remove("keyValues");
    }
    pair.get(1).and_then(Value::as_str).map(str::to_string)
}

fn restore_id(node: &mut Value) {
    let Some(id) = take_key_value(node, ID) else {
        return;
    };
    if let Some(attrs) = node.get_mut("attrs").and_then(Value::as_object_mut) {
        let mut ordered = Map::with_capacity(attrs.len() + 1);
        ordered.insert(Key::from("id"), Value::String(id.into()));
        for (key, value) in std::mem::replace(attrs, Map::with_capacity(0)) {
            ordered.insert(key, value);
        }
        *attrs = ordered;
    }
}

fn note_of(node: &mut Value) -> Option<Value> {
    if node.get("type").and_then(Value::as_str) != Some("span") {
        return None;
    }
    take_key_value(node, NOTE)?;
    let mut note = Map::with_capacity(3);
    note.insert(Key::from("type"), Value::from("inline_footnote"));
    let children = node
        .get_mut("children")
        .map_or_else(|| Value::Array(Vec::new()), Value::take);
    note.insert(Key::from("children"), children);
    if let Some(attrs) = node
        .get_mut("attrs")
        .filter(|a| a.as_object().is_some_and(|o| o.len() > 0))
    {
        note.insert(Key::from("attrs"), attrs.take());
    }
    Some(Value::Object(note))
}
