//! The references that a heading resolved (C2-H-083), with each definition
//! looked up as the resolver does: own file first, then outward (C2-N-054).

use super::{heading_id, tree, visit, visit_read};
use crate::ast::LinkRefForm;
use crate::ast::owned::{self, Node};
use crate::snippet::expand::{copy_files, has_copies};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

/// A reference link in the tree or in an extension slot.
pub(super) enum Reference<'x> {
    Link(&'x mut owned::Link),
    Slot(&'x mut Map<String, Value>),
}

enum At<'x> {
    Node(&'x mut Node),
    Slots(&'x mut Value),
}

/// A pre-order walk with the file of each node; file 0 is the document.
#[derive(Default)]
struct Files {
    /// The including file of each file.
    outer: Vec<Option<usize>>,
    /// The nodes walked so far.
    place: usize,
    /// The file of each snippet copy, by its place (C2-N-092).
    copies: HashMap<usize, usize>,
}

impl Files {
    fn new(copies: HashMap<usize, usize>) -> Self {
        Self {
            outer: vec![None],
            place: 0,
            copies,
        }
    }

    fn walk(&mut self, node: &mut Node, file: usize, f: &mut dyn FnMut(At<'_>, usize)) {
        let file = self.copies.get(&self.place).copied().unwrap_or(file);
        self.place += 1;
        f(At::Node(node), file);
        let inside = if matches!(node, Node::Include(_)) {
            self.outer.push(Some(file));
            self.outer.len() - 1
        } else {
            file
        };
        tree::each_child(node, false, &mut |child| self.walk(child, inside, f));
        if let Some(slots) = tree::slots(node) {
            f(At::Slots(slots), file);
        }
    }
}

/// The heading ids and the files that define each key.
#[derive(Default)]
struct Targets {
    ids: HashSet<String>,
    definitions: HashMap<String, Vec<usize>>,
    outer: Vec<Option<usize>>,
}

impl Targets {
    fn read(doc: &mut owned::Document) -> Self {
        let mut targets = Self::default();
        let mut files = Files::new(HashMap::new());
        for node in &mut doc.children {
            files.walk(node, 0, &mut |at, file| match at {
                At::Node(Node::Heading(h)) => targets.ids.extend(tree::heading_id(h)),
                At::Node(Node::LinkReferenceDefinition(d)) => targets.define(&d.key, file),
                At::Node(_) => {}
                At::Slots(slots) => visit_read(slots, &mut |node| targets.slot(node, file)),
            });
        }
        targets.outer = files.outer;
        for files in targets.definitions.values_mut() {
            files.sort_unstable();
        }
        targets
    }

    fn slot(&mut self, node: &Map<String, Value>, file: usize) {
        match node.get("type").and_then(Value::as_str) {
            Some("heading") => self.ids.extend(heading_id(node)),
            Some("link_reference_definition") => {
                if let Some(key) = node.get("key").and_then(Value::as_str) {
                    self.define(key, file);
                }
            }
            _ => {}
        }
    }

    fn define(&mut self, key: &str, file: usize) {
        let files = self.definitions.entry(key.to_string()).or_default();
        if files.last() != Some(&file) {
            files.push(file);
        }
    }

    fn defines(&self, key: &str, file: usize) -> bool {
        let Some(files) = self.definitions.get(key) else {
            return false;
        };
        let mut at = Some(file);
        while let Some(file) = at {
            if files.binary_search(&file).is_ok() {
                return true;
            }
            at = self.outer.get(file).copied().flatten();
        }
        false
    }

    /// Whether a snippet copy, whose nodes have no position, holds a link to a heading with a key that some file defines.
    fn copied(&self, doc: &mut owned::Document) -> bool {
        let open = |key: Option<&str>, href: Option<&str>| {
            key.is_some_and(|key| self.definitions.contains_key(key))
                && href
                    .and_then(|href| href.strip_prefix('#'))
                    .is_some_and(|id| self.ids.contains(id))
        };
        let mut found = false;
        let mut files = Files::new(HashMap::new());
        for node in &mut doc.children {
            files.walk(node, 0, &mut |at, _| match at {
                At::Node(Node::Link(link)) if link.pos.is_none() => {
                    found |= open(link.key.as_deref(), link.href.as_deref());
                }
                At::Node(_) => {}
                At::Slots(slots) => visit_read(slots, &mut |node| {
                    let text = |name: &str| node.get(name).and_then(Value::as_str);
                    found |= !node.contains_key("pos") && open(text("key"), text("href"));
                }),
            });
        }
        found
    }

    /// `frozen` is the data of a link that an extension froze before.
    fn heads(
        &self,
        (namespace, key, href): (Option<&str>, Option<&str>, Option<&str>),
        frozen: Option<&Value>,
        file: usize,
    ) -> bool {
        href.and_then(|href| href.strip_prefix('#'))
            .is_some_and(|id| self.ids.contains(id))
            && (key.is_some_and(|key| namespace == Some("link") && !self.defines(key, file))
                || frozen.and_then(Value::as_object).is_some_and(|data| {
                    data.values().any(|v| {
                        v.as_str()
                            .is_some_and(|s| s.starts_with("heading-reference\0"))
                    })
                }))
    }
}

/// Visits each reference that a heading resolved, frozen or not.
pub(super) fn heading_references(doc: &mut owned::Document, f: &mut dyn FnMut(Reference<'_>)) {
    let targets = Targets::read(doc);
    if targets.ids.is_empty() {
        return;
    }
    let copies = if targets.outer.len() > 1 && has_copies() && targets.copied(doc) {
        copy_files(doc)
    } else {
        HashMap::new()
    };
    let mut files = Files::new(copies);
    for node in &mut doc.children {
        files.walk(node, 0, &mut |at, file| match at {
            At::Node(Node::Link(link)) => {
                let parts = (
                    link.namespace.as_deref(),
                    link.key.as_deref(),
                    link.href.as_deref(),
                );
                if targets.heads(parts, link.data.as_deref(), file) {
                    f(Reference::Link(link));
                }
            }
            At::Node(_) => {}
            At::Slots(slots) => visit(slots, &mut |node| {
                let text = |name: &str| node.get(name).and_then(Value::as_str);
                if text("type") == Some("link")
                    && targets.heads(
                        (text("namespace"), text("key"), text("href")),
                        node.get("data"),
                        file,
                    )
                {
                    f(Reference::Slot(node));
                }
            }),
        });
    }
}

/// The render looks a reference up by heading text, so a transform that edits that text freezes the references first.
pub(super) fn freeze(doc: &mut owned::Document, owner: &str) {
    heading_references(doc, &mut |reference| match reference {
        Reference::Link(link) if link.key.is_some() => {
            let key = link.key.as_deref().unwrap_or_default();
            let marker = frozen_reference(key, link.ref_form);
            let mut data = link
                .data
                .take()
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_default();
            data.insert(owner.into(), marker.into());
            link.key = None;
            link.namespace = None;
            link.ref_form = None;
            link.data = Some(Box::new(Value::Object(data)));
        }
        Reference::Slot(node) if node.contains_key("key") => {
            let key = node.get("key").and_then(Value::as_str).unwrap_or_default();
            let form = match node.get("refForm").and_then(Value::as_str) {
                Some("collapsed") => Some(LinkRefForm::Collapsed),
                Some("shortcut") => Some(LinkRefForm::Shortcut),
                _ => Some(LinkRefForm::Full),
            };
            let marker = frozen_reference(key, form);
            let mut data = node
                .remove("data")
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_default();
            data.insert(owner.into(), marker.into());
            node.remove("key");
            node.remove("namespace");
            node.remove("refForm");
            node.insert("data".into(), Value::Object(data));
        }
        _ => {}
    });
}

fn frozen_reference(key: &str, form: Option<LinkRefForm>) -> String {
    let form = match form {
        Some(LinkRefForm::Collapsed) => 'c',
        Some(LinkRefForm::Shortcut) => 's',
        _ => 'f',
    };
    format!("heading-reference\0{form}{key}")
}

pub(super) fn frozen_xref(key: &str) -> String {
    format!("heading-xref\0{key}")
}

pub(super) fn marked_data(data: Option<Box<Value>>, owner: &str, marker: String) -> Box<Value> {
    let mut data = data
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    data.insert(owner.into(), marker.into());
    Box::new(Value::Object(data))
}
