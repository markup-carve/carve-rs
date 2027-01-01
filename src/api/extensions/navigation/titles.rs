//! The headings of a view and the titles that a transform writes again elsewhere. Such a copy resolves as in the file
//! of its heading (C2-N-054, C2-N-055), and a snippet copy in it as in the file of its definition (C2-N-092).

use super::references::{frozen_xref, marked_data};
use super::tree;
use crate::api::standard::owned_plain_text as plain_text;
use crate::ast::owned::{self, Node, from_value, to_value};
use crate::resolve::files::{CONTENT, COPY_FILE, INCLUDE, OWN, copy_number};
use crate::snippet::expand::{copy_files, has_copies};
use serde_json::{Map, Value};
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

fn name_file(data: &mut Option<Box<Value>>, field: &str, file: usize) {
    let data = data.get_or_insert_with(|| Box::new(Value::Object(Map::new())));
    let named = data.as_object_mut().and_then(|data| {
        let named = data
            .entry(COPY_FILE)
            .or_insert_with(|| Value::Object(Map::new()));
        named.as_object_mut()
    });
    if let Some(named) = named {
        named.insert(field.into(), file.into());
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
    let includes = number_includes(&mut doc.children);
    if includes.is_some() {
        tree::declare(doc, COPY_FILE, &[]);
    }
    let mut copies = if includes.is_some() && has_copies() {
        copy_files(doc)
    } else {
        HashMap::new()
    };
    for file in copies.values_mut() {
        let number = file
            .checked_sub(1)
            .and_then(|at| includes.as_ref()?.get(at));
        *file = number.copied().unwrap_or(0);
    }
    let mut reader = Reader {
        only_top,
        scoped: includes.is_some(),
        copies,
        place: 0,
        found: Vec::new(),
    };
    for node in &doc.children {
        reader.node(node, 0, true);
    }
    reader.found
}

/// Numbers the includes that have no number yet. Returns the numbers in the order in which [`copy_files`] counts the
/// includes, `None` for a view without one.
fn number_includes(nodes: &mut owned::Children) -> Option<Vec<usize>> {
    let mut last = None;
    let mut find = |node: &mut Node| {
        if let Node::Include(include) = node {
            last = last.max(Some(
                copy_number(include.data.as_deref(), INCLUDE).unwrap_or(0),
            ));
        }
        true
    };
    tree::walk(nodes, true, &mut find);
    let mut numbering = Numbering {
        last: last?,
        counted: Vec::new(),
    };
    for node in nodes {
        numbering.node(node, true);
    }
    Some(numbering.counted)
}

struct Numbering {
    last: usize,
    counted: Vec<usize>,
}

impl Numbering {
    fn node(&mut self, node: &mut Node, counted: bool) {
        if let Node::Include(include) = node {
            let number = copy_number(include.data.as_deref(), INCLUDE).unwrap_or_else(|| {
                self.last += 1;
                name_file(&mut include.data, INCLUDE, self.last);
                self.last
            });
            if counted {
                self.counted.push(number);
            }
        }
        let before = self.last;
        tree::each_child(node, false, &mut |child| self.node(child, counted));
        tree::each_slot_node(node, &mut |child| self.node(child, false));
        let fallback = match node {
            Node::BlockExtension(e) => Some(&mut e.fallback),
            Node::InlineExtension(e) => e.fallback.as_mut(),
            _ => None,
        };
        // A fallback holds the same includes as the slots, in the same order.
        if let Some(fallback) = fallback {
            let after = std::mem::replace(&mut self.last, before);
            fallback
                .iter_mut()
                .for_each(|child| self.node(child, false));
            self.last = self.last.max(after);
        }
    }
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

/// A pre-order walk that counts the nodes as [`copy_files`] does: without extension slots.
struct Reader {
    only_top: bool,
    scoped: bool,
    copies: HashMap<usize, usize>,
    place: usize,
    found: Vec<Heading>,
}

impl Reader {
    fn node(&mut self, node: &Node, file: usize, top: bool) {
        let file = self.copies.get(&self.place).copied().unwrap_or(file);
        self.place += 1;
        if let Node::Heading(heading) = node {
            let title = (!self.copies.is_empty())
                .then(|| marked_copies(&heading.children, self.place, &self.copies));
            self.heading(heading, title.as_deref(), file, top);
        }
        let inside = file_inside(node, file);
        let top = top && matches!(node, Node::Include(include) if include.children.is_some());
        match node {
            Node::BlockExtension(e) => e.children.iter().for_each(|c| self.node(c, inside, top)),
            Node::InlineExtension(e) => e.children.iter().for_each(|c| self.node(c, inside, top)),
            _ => node.for_each_child(&mut |child| self.node(child, inside, top)),
        }
        self.slots(node, file);
    }

    fn slots(&mut self, node: &Node, file: usize) {
        let slots = match node {
            Node::BlockExtension(e) => e.slots.as_ref(),
            Node::InlineExtension(e) => e.slots.as_ref(),
            _ => None,
        };
        for child in slots.into_iter().flatten().flat_map(|slot| &slot.nodes) {
            self.slot_node(child, file);
        }
    }

    fn slot_node(&mut self, node: &Node, file: usize) {
        if let Node::Heading(heading) = node {
            self.heading(heading, None, file, false);
        }
        let file = file_inside(node, file);
        match node {
            Node::BlockExtension(e) => e.children.iter().for_each(|c| self.slot_node(c, file)),
            Node::InlineExtension(e) => e.children.iter().for_each(|c| self.slot_node(c, file)),
            _ => node.for_each_child(&mut |child| self.slot_node(child, file)),
        }
        self.slots(node, file);
    }

    fn heading(
        &mut self,
        heading: &owned::Heading,
        title: Option<&[Node]>,
        file: usize,
        top: bool,
    ) {
        if self.only_top && !top {
            return;
        }
        self.found.push(Heading {
            level: u8::try_from(heading.level).unwrap_or(0),
            id: tree::heading_id(heading),
            top,
            title: Title {
                nodes: tree::derived(title.unwrap_or(&heading.children)),
                file: self.scoped.then_some(file),
            },
        });
    }
}

/// A copy of the title at `place` in which each snippet copy names its file.
fn marked_copies(title: &[Node], mut place: usize, copies: &HashMap<usize, usize>) -> Vec<Node> {
    fn walk(node: &mut Node, place: &mut usize, copies: &HashMap<usize, usize>) {
        let file = copies.get(place);
        *place += 1;
        tree::each_child(node, false, &mut |child| walk(child, place, copies));
        if let Some(file) = file {
            // A fallback stands in place of its extension, whose mark is lost then.
            if let Node::InlineExtension(_) = node {
                node.for_each_child_mut(&mut |child| mark_own(child, *file));
            }
            mark_own(node, *file);
        }
    }
    let mut title = title.to_vec();
    for node in &mut title {
        walk(node, &mut place, copies);
    }
    title
}

fn mark_own(node: &mut Node, file: usize) {
    let named = |data: &Value| data.get(COPY_FILE).is_some_and(|f| f.get(OWN).is_some());
    if node.data().is_some_and(named) {
        return;
    }
    let Ok(Value::Object(mut value)) = to_value(node) else {
        return;
    };
    let mut data = value.remove("data").map(Box::new);
    name_file(&mut data, OWN, file);
    value.extend(data.map(|data| ("data".to_string(), *data)));
    if let Ok(marked) = from_value(Value::Object(value)) {
        *node = marked;
    }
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
        tree::walk(&mut nodes, true, &mut |node| {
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
