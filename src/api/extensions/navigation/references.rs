//! The references that a heading resolved (C2-H-083), with each definition
//! looked up as the resolver does: own file first, then outward (C2-N-054).

use super::{Value, tree};
use crate::ast::LinkRefForm;
use crate::ast::owned::{self, Node};
use crate::ast::preorder::{View, WalkMut};
use crate::html::frozen_use;
use crate::snippet::expand::{copy_files, has_copies};
use std::collections::{HashMap, HashSet};

/// A reference link in the tree or in an extension slot.
pub(super) enum Reference<'x> {
    Link(&'x mut owned::Link),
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

    /// Visits each node with its file. A slot node and what it holds stand in the file of its
    /// extension and take no place of their own.
    fn walk(&mut self, nodes: &mut [Node], f: &mut dyn FnMut(&mut Node, usize)) {
        let mut walk = WalkMut::new(nodes, (0, false));
        while let Some((node, (file, slot))) = walk.next() {
            if slot {
                f(node, file);
                walk.enter(node, View::Shown, &(file, true));
                continue;
            }
            let file = self.copies.get(&self.place).copied().unwrap_or(file);
            self.place += 1;
            f(node, file);
            let inside = if matches!(node, Node::Include(_)) {
                self.outer.push(Some(file));
                self.outer.len() - 1
            } else {
                file
            };
            walk.enter_apart(node, View::Shown, &(inside, false), &(file, true));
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
        files.walk(&mut doc.children, &mut |node, file| match node {
            Node::Heading(h) => targets.ids.extend(tree::heading_id(h)),
            Node::LinkReferenceDefinition(d) => targets.define(&d.key, file),
            _ => {}
        });
        targets.outer = files.outer;
        for files in targets.definitions.values_mut() {
            files.sort_unstable();
        }
        targets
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
        files.walk(&mut doc.children, &mut |node, _| {
            if let Node::Link(link) = node
                && link.pos.is_none()
            {
                found |= open(link.key.as_deref(), link.href.as_deref());
            }
        });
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
                            .is_some_and(|s| s.starts_with(frozen_use::REFERENCE))
                    })
                }))
    }
}

/// Leaves a position only on the footnote marks outside every snippet copy, whatever a transform did to them.
pub(in crate::api::extensions) fn unplace_copied_marks(doc: &mut owned::Document) {
    let copies = copy_files(doc);
    let mut place = 0;
    // Slot nodes take no place of their own.
    let mut walk = WalkMut::new(&mut doc.children, (false, false));
    while let Some((node, (mut copied, slot))) = walk.next() {
        if !slot {
            copied |= copies.contains_key(&place);
            place += 1;
        }
        if let Node::FootnoteRef(mark) = node {
            mark.pos = (!copied).then(owned::Pos::default);
        }
        walk.enter_apart(node, View::Shown, &(copied, slot), &(copied, true));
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
    files.walk(&mut doc.children, &mut |node, file| {
        let Node::Link(link) = node else {
            return;
        };
        let parts = (
            link.namespace.as_deref(),
            link.key.as_deref(),
            link.href.as_deref(),
        );
        if targets.heads(parts, link.data.as_deref(), file) {
            f(Reference::Link(link));
        }
    });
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
        Reference::Link(_) => {}
    });
}

fn frozen_reference(key: &str, form: Option<LinkRefForm>) -> String {
    let form = match form {
        Some(LinkRefForm::Collapsed) => 'c',
        Some(LinkRefForm::Shortcut) => 's',
        _ => 'f',
    };
    format!("{}{form}{key}", frozen_use::REFERENCE)
}

pub(super) fn frozen_xref(key: &str) -> String {
    format!("{}{key}", frozen_use::XREF)
}

pub(super) fn marked_data(data: Option<Box<Value>>, owner: &str, marker: String) -> Value {
    let mut data = data
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    data.insert(owner.into(), marker.into());
    Value::Object(data)
}
