//! The headings of a view and the titles that a transform writes again elsewhere. Such a copy resolves as in the file
//! of its heading (C2-N-054, C2-N-055), and a snippet copy in it as in the file that its nodes name (C2-N-092).

use super::references::{frozen_xref, marked_data};
use super::tree;
use crate::api::standard::owned_plain_text as plain_text;
use crate::ast::owned::{self, Node};
use crate::ast::preorder::{Lists, View, Walk, reverse_from, visit, visit_mut};
use crate::resolve::files::{CONTENT, COPY_FILE, INCLUDE, copy_number, name_file};
use crate::snippet::expand::keep_files;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

/// The title of a heading as its copies show it.
#[derive(Clone, Default)]
pub(super) struct Title {
    pub(super) nodes: Vec<Node>,
    /// The number of the include whose file the title is read in, 0 for the document; `None` in a view of one file.
    pub(super) file: Option<usize>,
}

impl Title {
    /// Marks the node that holds a copy of the title, by its `data`.
    pub(super) fn mark(&self, holder: &mut Option<Box<Value>>) {
        if let Some(file) = self.file {
            name_file(holder, CONTENT, file);
        }
    }
}

pub(super) struct Heading {
    pub(super) level: u8,
    pub(super) id: Option<String>,
    /// C2-X-077: a section wraps it. Only expanded includes stand around it.
    pub(super) top: bool,
    pub(super) title: Title,
}

/// The headings outside of fallbacks in document order, or only the top-level ones. Numbers the includes that their
/// titles name, so that a later transform can move them.
pub(super) fn headings(doc: &mut owned::Document, only_top: bool) -> Vec<Heading> {
    let scoped = number_includes(&mut doc.children);
    if scoped {
        tree::declare(doc, COPY_FILE, &[]);
    }
    let found = read(&doc.children, only_top, scoped);
    if scoped {
        let files = found.iter().filter_map(|heading| heading.title.file);
        keep_files(doc, files.collect());
    }
    found
}

/// Numbers the includes that have no number yet. False for a view without one.
fn number_includes(nodes: &mut [Node]) -> bool {
    let mut last = None;
    visit(nodes, View::All, |node| {
        if let Node::Include(include) = node {
            let own = copy_number(include.data.as_deref(), INCLUDE);
            last = last.max(Some(own.unwrap_or(0)));
        }
        true
    });
    let Some(mut last) = last else {
        return false;
    };
    let mut open = vec![Step::Nodes(nodes.iter_mut())];
    while let Some(step) = open.pop() {
        match step {
            Step::Nodes(mut nodes) => {
                let Some(node) = nodes.next() else {
                    continue;
                };
                open.push(Step::Nodes(nodes));
                number(node, &mut last, &mut open);
            }
            Step::Fallback(nodes, before) => {
                open.push(Step::Number(last));
                open.push(Step::Nodes(nodes.iter_mut()));
                last = before;
            }
            Step::Number(after) => last = last.max(after),
        }
    }
    true
}

/// What the numbering does next.
enum Step<'r> {
    Nodes(std::slice::IterMut<'r, Node>),
    /// A fallback holds the same includes as the children and slots, in the same order, so the numbers start again.
    Fallback(&'r mut [Node], usize),
    Number(usize),
}

fn number<'r>(node: &'r mut Node, last: &mut usize, open: &mut Vec<Step<'r>>) {
    let first = open.len();
    let (children, slots, fallback) = match node {
        Node::BlockExtension(e) => (&mut e.children, &mut e.slots, Some(&mut e.fallback)),
        Node::InlineExtension(e) => (&mut e.children, &mut e.slots, e.fallback.as_mut()),
        node => {
            if let Node::Include(include) = node
                && copy_number(include.data.as_deref(), INCLUDE).is_none()
            {
                *last += 1;
                name_file(&mut include.data, INCLUDE, *last);
            }
            node.lists_mut(View::All, &mut |_, list| open.push(Step::Nodes(list.iter_mut())));
            reverse_from(open, first);
            return;
        }
    };
    open.push(Step::Nodes(children.iter_mut()));
    let slots = slots.iter_mut().flat_map(owned::ExtensionSlots::iter_mut);
    open.extend(slots.map(|slot| Step::Nodes(slot.nodes.iter_mut())));
    open.extend(fallback.map(|nodes| Step::Fallback(nodes, *last)));
    reverse_from(open, first);
}

/// The number of the include, or `file` for another node.
fn file_inside(node: &Node, file: usize) -> usize {
    match node {
        Node::Include(include) => copy_number(include.data.as_deref(), INCLUDE).unwrap_or(file),
        _ => file,
    }
}

/// The top-level headings, in the order of [`headings`].
pub(super) fn each_top(nodes: &mut owned::Children, f: &mut dyn FnMut(&mut owned::Heading)) {
    for node in nodes {
        match node {
            Node::Heading(heading) => f(heading),
            Node::Include(include) => {
                if let Some(children) = &mut include.children {
                    each_top(children, f);
                }
            }
            _ => {}
        }
    }
}

/// The headings of [`headings`], each with the number of its file where the view is `scoped`.
fn read(nodes: &[Node], only_top: bool, scoped: bool) -> Vec<Heading> {
    let mut found = Vec::new();
    let mut walk = Walk::new(nodes, (0, true));
    while let Some((node, (file, top))) = walk.next() {
        if let Node::Heading(heading) = node
            && (top || !only_top)
        {
            found.push(Heading {
                level: u8::try_from(heading.level).unwrap_or(0),
                id: tree::heading_id(heading),
                top,
                title: Title {
                    nodes: tree::derived(&heading.children),
                    file: scoped.then_some(file),
                },
            });
        }
        let top = top && matches!(node, Node::Include(include) if include.children.is_some());
        walk.enter(node, View::Shown, &(file_inside(node, file), top));
    }
    found
}

/// Heading titles by id and the copies a cross-reference writes of them.
pub(super) struct Titles {
    texts: BTreeMap<String, Title>,
    plain: HashMap<String, String>,
    frozen: HashMap<String, Vec<Node>>,
    frozen_json: HashMap<String, Vec<Value>>,
}

impl Titles {
    /// The title of the first heading with each id, read before any transform edits one (C2-I-096).
    pub(super) fn new(headings: Vec<Heading>) -> Self {
        let mut texts = BTreeMap::new();
        for heading in headings {
            if let Some(id) = heading.id {
                texts.entry(id).or_insert(heading.title);
            }
        }
        Self {
            texts,
            plain: HashMap::new(),
            frozen: HashMap::new(),
            frozen_json: HashMap::new(),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.texts.is_empty()
    }

    fn plain(&mut self, key: &str) -> Option<String> {
        if let Some(text) = self.plain.get(key) {
            return Some(text.clone());
        }
        let mut text = String::new();
        plain_text(&self.texts.get(key)?.nodes, &mut text, 0);
        self.plain.insert(key.to_string(), text.clone());
        Some(text)
    }

    /// carve#6540: a copy of `title` in which a cross-reference to a heading
    /// is a link holding that heading's plain title, so nothing is copied again.
    pub(super) fn copy(&mut self, title: &[Node], owner: &str) -> Vec<Node> {
        let mut nodes = title.to_vec();
        visit_mut(&mut nodes, View::All, |node| {
            let Node::Xref(x) = &*node else {
                return true;
            };
            if !tree::is_title_xref(x) {
                return true;
            }
            let Some(plain) = self.plain(x.key.as_str()) else {
                return true;
            };
            *node = Node::Link(Box::new(owned::Link {
                href: Some(format!("#{}", x.key.as_str()).into()),
                attrs: x.attrs.clone(),
                data: Some(Box::new(marked_data(
                    x.data.clone(),
                    owner,
                    frozen_xref(x.key.as_str()),
                ))),
                children: std::iter::once(tree::text(plain, None)).collect(),
                ..Default::default()
            }));
            false
        });
        nodes
    }

    pub(super) fn title(&self, key: &str) -> Option<&Title> {
        self.texts.get(key)
    }

    /// The children of the link a title cross-reference to `key` becomes.
    pub(super) fn frozen(&mut self, key: &str, owner: &str) -> Option<&[Node]> {
        if !self.frozen.contains_key(key) {
            let title = self.texts.get(key)?.nodes.clone();
            let copy = self.copy(&title, owner);
            self.frozen.insert(key.to_string(), copy);
        }
        self.frozen.get(key).map(Vec::as_slice)
    }

    pub(super) fn frozen_json(&mut self, key: &str, owner: &str) -> Option<&[Value]> {
        if !self.frozen_json.contains_key(key) {
            let json = self
                .frozen(key, owner)?
                .iter()
                .filter_map(|n| crate::ast::owned::to_value(n).ok())
                .collect();
            self.frozen_json.insert(key.to_string(), json);
        }
        self.frozen_json.get(key).map(Vec::as_slice)
    }
}
