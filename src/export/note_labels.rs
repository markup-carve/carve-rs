//! C2-N-098: the labels of the notes in an export, whose notes share one name space over all included files. The keys of
//! the arena copy change before the export reads it.

use super::{gfm_labels, row_results};
use crate::ast::{BlockExtension, Document, Node};
use crate::hash::{AddrMap, AddrSet};
use crate::include::holds_blocks;
use crate::resolve::files::inner;
use crate::resolve::order::slot_lists;
use crate::resolve::view::{LIST_TABLE, is_claimed_list_table, slot};
use crate::resolve::walk::visit_mut;
use std::collections::{HashMap, HashSet};

/// Labels the notes of a document that holds an expanded include, or for the Markdown export a label that GFM does not
/// read as one of its own, and resolves the rows of its list tables for the
/// Markdown export. `notes` tells whether the profile admits a footnote. Returns the authored keys of the
/// definitions it left without a label; then a reference is one of a note only with a number.
pub(super) fn apply<'a>(
    doc: &mut Document<'a>,
    markdown: bool,
    notes: bool,
    arena: &'a crate::Arena,
) -> Option<HashSet<String>> {
    let mut holds = Holds::default();
    holds.scan(doc.children);
    if markdown && holds.extension {
        visit_mut(doc.children, true, |node| match node {
            Node::BlockExtension(x) if is_list_table(x) => {
                row_results::fill(x);
                false
            }
            _ => true,
        });
    }
    if !(notes && (holds.include || (markdown && holds_unreadable(doc.children)))) {
        return None;
    }
    let mut unwritten = HashSet::new();
    let labels = Collector::new(markdown).labels(doc);
    visit_mut(doc.children, true, |node| {
        let at = inner(node);
        match node {
            Node::Footnote(x) => {
                if let Some(label) = labels.get(&at) {
                    x.key = arena.str(label);
                } else {
                    unwritten.insert(x.key.to_string());
                    x.key = "";
                }
            }
            Node::FootnoteRef(x) => match labels.get(&at) {
                Some(label) => {
                    x.key = arena.str(label);
                    x.number = x.number.or(Some(0));
                }
                None => x.number = None,
            },
            _ => {}
        }
        true
    });
    Some(unwritten)
}

/// Whether GFM does not read the label of a top-level note as one of its own; a later definition of a key is no note.
fn holds_unreadable(blocks: &[Node<'_>]) -> bool {
    let mut seen = HashSet::new();
    let keys = blocks.iter().filter_map(|node| match node {
        Node::Footnote(x) => Some(x.key),
        _ => None,
    });
    gfm_labels::replaces(keys.filter(|key| seen.insert(*key)))
}

#[derive(Default)]
struct Holds {
    include: bool,
    extension: bool,
}

impl Holds {
    fn scan(&mut self, nodes: &[Node<'_>]) {
        for node in nodes {
            match node {
                Node::Include(x) => {
                    self.include |= x.children.is_some();
                    self.scan(x.children.as_deref().unwrap_or_default());
                }
                Node::BlockExtension(x) => {
                    self.extension = true;
                    self.scan(&*x.children);
                    self.scan(&*x.fallback);
                    for slot in x.slots.as_deref().unwrap_or_default() {
                        self.scan(&*slot.nodes);
                    }
                }
                _ if holds_blocks(node) => {
                    node.for_each_child(&mut |child| self.scan(std::slice::from_ref(child)));
                }
                _ => {}
            }
        }
    }
}

/// Whether the Markdown export writes the rows, as `list_table::list_table_rows` tells for the exported value.
fn is_list_table(x: &BlockExtension<'_>) -> bool {
    let Some(Node::List(outer)) = slot(x, "rows").first() else {
        return false;
    };
    is_claimed_list_table(x)
        && !outer.children.is_empty()
        && outer.children.iter().all(|row| {
            let mut blocks = row.children().unwrap_or_default().iter();
            // Every list gives cells; another block needs a cell before it.
            let first = blocks.find(|b| !matches!(b, Node::List(l) if l.children.is_empty()));
            matches!(first, Some(Node::List(_)))
        })
}

const fn one<'r, 'a>(list: &'r [Node<'a>]) -> [&'r [Node<'a>]; 5] {
    [list, &[], &[], &[], &[]]
}

/// The lists below a node that the export writes, in the order of C2-H-087: the caption of a list table comes first.
pub(super) fn written<'r, 'a>(node: &'r Node<'a>, rows: bool) -> [&'r [Node<'a>]; 5] {
    match node {
        Node::BlockExtension(x) if rows && is_list_table(x) => {
            [slot(x, "caption"), slot(x, "rows"), &[], &[], &[]]
        }
        Node::BlockExtension(x) if x.fallback.is_empty() => one(&*x.children),
        Node::BlockExtension(x) if !rows && x.name == LIST_TABLE => {
            [slot(x, "caption"), &*x.fallback, &[], &[], &[]]
        }
        Node::BlockExtension(x) => one(&*x.fallback),
        Node::InlineExtension(x) => match x.fallback.as_deref() {
            Some(fallback) if x.name.contains('.') => one(fallback),
            _ => one(&*x.children),
        },
        Node::SnippetDefinition(_) => one(&[]),
        _ => slot_lists(node),
    }
}

/// C2-N-055: the notes of one file, and the file that includes it.
struct File<'r, 'a> {
    outer: Option<usize>,
    notes: HashMap<&'a str, &'r Node<'a>>,
}

struct Collector<'r, 'a> {
    /// Whether this is the Markdown export, which writes the rows of a list table and not its fallback.
    markdown: bool,
    /// File 0 is the top-level document.
    files: Vec<File<'r, 'a>>,
    /// The file of each expanded include, by its address.
    included: AddrMap<usize, usize>,
    /// The definitions in document order. One in an include below a duplicate definition is marked; it is
    /// written only where a reference reaches it.
    definitions: Vec<(&'r Node<'a>, bool)>,
    /// The file of each definition, by its address.
    file_of: AddrMap<usize, usize>,
    /// Each later definition of a key within one file, with the first one.
    duplicates: Vec<(usize, usize)>,
    /// The definition of each reference, both by address.
    targets: Vec<(usize, usize)>,
    /// The notes in the order of their first reference (C2-H-087), whose content follows the body.
    queue: Vec<(&'r Node<'a>, usize)>,
    queued: AddrSet<usize>,
    walked: usize,
}

impl<'r, 'a> Collector<'r, 'a> {
    fn new(markdown: bool) -> Self {
        Self {
            markdown,
            files: Vec::new(),
            included: AddrMap::default(),
            definitions: Vec::new(),
            file_of: AddrMap::default(),
            duplicates: Vec::new(),
            targets: Vec::new(),
            queue: Vec::new(),
            queued: AddrSet::default(),
            walked: 0,
        }
    }

    /// The label of each written definition and of each reference that finds one, by address.
    fn labels(mut self, doc: &'r Document<'a>) -> AddrMap<usize, String> {
        self.read(&*doc.children);
        self.walk(&*doc.children, 0);
        self.walk_queue();
        let mut order: Vec<&Node<'a>> = self.queue.iter().map(|(note, _)| *note).collect();
        let referenced: AddrSet<usize> = order.iter().map(|note| inner(note)).collect();
        // The references in a note that nothing uses reach their notes too, but use none.
        let definitions = std::mem::take(&mut self.definitions);
        for &(note, lost) in &definitions {
            if !lost {
                let file = self.file_of.get(&inner(note)).copied().unwrap_or(0);
                self.enqueue(note, file);
            }
        }
        self.walk_queue();
        for (note, lost) in definitions {
            let written = !lost || self.queued.contains(&note.payload_addr());
            if written && !referenced.contains(&inner(note)) {
                order.push(note);
            }
        }
        order.retain(|note| matches!(note, Node::Footnote(_)));
        let mut written = labels_of(&order);
        if self.markdown {
            gfm_labels::replace(&mut written);
        }
        let mut labels: AddrMap<usize, String> =
            order.iter().map(|note| inner(note)).zip(written).collect();
        for (at, note) in self.duplicates.iter().chain(&self.targets) {
            if let Some(label) = labels.get(note).cloned() {
                labels.insert(*at, label);
            }
        }
        labels
    }

    /// Reads every file first, since a snippet copy may stand before the include of its definition (C2-N-092).
    fn read(&mut self, top: &'r [Node<'a>]) {
        self.file(top, None);
        let mut pending: Vec<_> = top.iter().rev().map(|n| (n, (0, false))).collect();
        while let Some((node, (mut file, mut lost))) = pending.pop() {
            match node {
                Node::Text(_) => continue,
                Node::Footnote(x) => {
                    if self.file_of.contains_key(&inner(node)) {
                        self.definitions.push((node, lost));
                    } else {
                        let file = self.files.get(file);
                        lost |= file.is_some_and(|file| file.notes.contains_key(x.key));
                    }
                }
                Node::Include(x) => {
                    if let Some(children) = x.children.as_deref() {
                        file = self.file(children, Some(file));
                        let at = node.payload_addr();
                        self.included.insert(at, file);
                        // A copy names the include by its twin, which the export may not walk.
                        let twin = crate::snippet::expand::first_twin(at);
                        self.included.entry(twin).or_insert(file);
                    }
                }
                _ => {}
            }
            self.push(&mut pending, node, (file, lost));
        }
    }

    fn file(&mut self, children: &'r [Node<'a>], outer: Option<usize>) -> usize {
        let at = self.files.len();
        let mut notes: HashMap<&'a str, &'r Node<'a>> = HashMap::new();
        for child in children {
            let Node::Footnote(x) = child else { continue };
            if let Some(first) = notes.get(x.key) {
                self.duplicates.push((inner(child), inner(first)));
            } else {
                notes.insert(x.key, child);
                self.file_of.insert(inner(child), at);
            }
        }
        self.files.push(File { outer, notes });
        at
    }

    fn push<T: Copy>(&self, pending: &mut Vec<(&'r Node<'a>, T)>, node: &'r Node<'a>, place: T) {
        let lists = written(node, self.markdown);
        pending.extend(
            lists
                .into_iter()
                .flatten()
                .rev()
                .map(|child| (child, place)),
        );
    }

    /// Visits the nodes and those below them in source order.
    fn walk(&mut self, nodes: &'r [Node<'a>], file: usize) {
        let mut pending: Vec<_> = nodes.iter().rev().map(|node| (node, file)).collect();
        while let Some((node, mut file)) = pending.pop() {
            if let Some(origin) = crate::snippet::expand::copy_scope(node) {
                file = self.included.get(&origin).copied().unwrap_or(0);
            }
            match node {
                Node::Text(_) | Node::Footnote(_) => continue,
                Node::FootnoteRef(x) => {
                    self.reach(node, x.key, file);
                    continue;
                }
                Node::InlineFootnote(_) => {
                    self.enqueue(node, file);
                    continue;
                }
                Node::Include(_) => {
                    file = self
                        .included
                        .get(&node.payload_addr())
                        .copied()
                        .unwrap_or(file);
                }
                _ => {}
            }
            self.push(&mut pending, node, file);
        }
    }

    fn walk_queue(&mut self) {
        while let Some(&(note, file)) = self.queue.get(self.walked) {
            self.walked += 1;
            self.walk(note.children().unwrap_or_default(), file);
        }
    }

    fn enqueue(&mut self, note: &'r Node<'a>, file: usize) {
        if self.queued.insert(note.payload_addr()) {
            self.queue.push((note, file));
        }
    }

    fn reach(&mut self, reference: &Node<'a>, key: &str, file: usize) {
        let mut at = Some(file);
        while let Some(file) = at.and_then(|at| self.files.get(at)) {
            if let Some(&note) = file.notes.get(key) {
                self.targets.push((inner(reference), inner(note)));
                let file = self.file_of.get(&inner(note)).copied().unwrap_or(0);
                self.enqueue(note, file);
                return;
            }
            at = file.outer;
        }
    }
}

/// The first note keeps its label; a later one takes the first of `-2`, `-3`, ... that no note has, written or generated.
fn labels_of(order: &[&Node<'_>]) -> Vec<String> {
    let key = |note: &Node<'_>| match note {
        Node::Footnote(x) => x.key.to_string(),
        _ => String::new(),
    };
    let mut taken: HashSet<String> = order.iter().map(|note| key(note)).collect();
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut labels = Vec::with_capacity(order.len());
    for note in order {
        let key = key(note);
        let count = counts.entry(key.clone()).or_insert(0);
        *count += 1;
        let mut label = key.clone();
        if *count > 1 {
            label = format!("{key}-{count}");
            while !taken.insert(label.clone()) {
                *count += 1;
                label = format!("{key}-{count}");
            }
        }
        labels.push(label);
    }
    labels
}
