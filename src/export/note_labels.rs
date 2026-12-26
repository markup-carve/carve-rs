//! C2-N-098: the labels of the notes in an export, whose notes share one name space over all included files. The keys of
//! the arena copy change before the export reads it.

use crate::ast::{BlockExtension, Document, Node};
use crate::hash::{AddrMap, AddrSet};
use crate::include::holds_blocks;
use crate::resolve::files::inner;
use crate::resolve::order::slot_lists;
use crate::resolve::walk::visit_mut;
use std::collections::{HashMap, HashSet};

/// Labels the notes of a document that holds an expanded include, and numbers the captions in the rows of its list tables
/// for the Markdown export. `notes` tells whether the profile admits a footnote. Returns whether it labeled; then a reference is one of a note only with a number.
pub(super) fn apply<'a>(
    doc: &mut Document<'a>,
    markdown: bool,
    notes: bool,
    arena: &'a crate::Arena,
) -> bool {
    let mut holds = Holds::default();
    holds.scan(doc.children);
    if markdown && holds.extension {
        visit_mut(doc.children, true, |node| match node {
            Node::BlockExtension(x) if is_list_table(x) => {
                number_rows(x);
                false
            }
            _ => true,
        });
    }
    let labeled = notes && holds.include;
    if labeled {
        let labels = Collector::new(markdown).labels(doc);
        visit_mut(doc.children, true, |node| {
            let at = inner(node);
            match node {
                Node::Footnote(x) => {
                    // The copy in the view of an extension that is not written is no note of its own.
                    x.key = labels.get(&at).map_or("", |label| arena.str(label));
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
    }
    labeled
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
                Node::Include(x) => self.include |= x.children.is_some(),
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

fn slot<'r, 'a>(x: &'r BlockExtension<'a>, name: &str) -> &'r [Node<'a>] {
    let slots = x.slots.as_deref().unwrap_or_default();
    slots
        .iter()
        .find(|slot| slot.name == name)
        .map_or(&[][..], |slot| &*slot.nodes)
}

/// Whether the Markdown export writes the rows, as `list_table::list_table_rows` tells for the exported value.
fn is_list_table(x: &BlockExtension<'_>) -> bool {
    let Some(Node::List(outer)) = slot(x, "rows").first() else {
        return false;
    };
    x.name == "carve.listTable"
        && x.version == "1"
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
fn written<'r, 'a>(node: &'r Node<'a>, rows: bool) -> [&'r [Node<'a>]; 5] {
    match node {
        Node::BlockExtension(x) if rows && is_list_table(x) => {
            [slot(x, "caption"), slot(x, "rows"), &[], &[], &[]]
        }
        Node::BlockExtension(x) if x.fallback.is_empty() => one(&*x.children),
        Node::BlockExtension(x) => one(&*x.fallback),
        Node::InlineExtension(x) => match x.fallback.as_deref() {
            Some(fallback) if x.name.contains('.') => one(fallback),
            _ => one(&*x.children),
        },
        Node::SnippetDefinition(_) => one(&[]),
        _ => slot_lists(node),
    }
}

/// Resolution numbers the captions of the fallback; the rows take the same numbers.
fn number_rows(x: &mut BlockExtension<'_>) {
    // The fallback can hold an include of the rows unexpanded; the captions outside it pair up all the same.
    let numbers = [true, false].into_iter().find_map(|includes| {
        let mut rows = Vec::new();
        let mut resolved = Vec::new();
        caption_numbers(slot(x, "rows"), true, includes, &mut rows);
        caption_numbers(&*x.fallback, false, includes, &mut resolved);
        (rows.len() == resolved.len()).then(|| {
            rows.into_iter()
                .zip(resolved)
                .filter_map(|((at, _), (_, n))| n.map(|n| (at, n)))
                .collect::<AddrMap<usize, i64>>()
        })
    });
    let Some(numbers) = numbers.filter(|numbers| !numbers.is_empty()) else {
        return;
    };
    for slot in x.slots.as_deref_mut().unwrap_or_default() {
        visit_mut(slot.nodes, true, |node| {
            let at = node.payload_addr();
            if let Node::CaptionNumber(number) = node
                && let Some(n) = numbers.get(&at)
            {
                number.n = Some(*n);
            }
            true
        });
    }
}

/// The caption numbers below `nodes` in source order, in the rows of the list tables or in their fallback.
fn caption_numbers(
    nodes: &[Node<'_>],
    rows: bool,
    includes: bool,
    out: &mut Vec<(usize, Option<i64>)>,
) {
    let mut pending: Vec<&Node<'_>> = nodes.iter().rev().collect();
    while let Some(node) = pending.pop() {
        match node {
            Node::CaptionNumber(x) => out.push((node.payload_addr(), x.n)),
            Node::Include(_) if !includes => {}
            _ => {
                let lists = written(node, rows);
                pending.extend(lists.into_iter().flatten().rev());
            }
        }
    }
}

/// C2-N-055: the notes of one file, and the file that includes it.
struct File<'r, 'a> {
    outer: Option<usize>,
    notes: HashMap<&'a str, &'r Node<'a>>,
}

struct Collector<'r, 'a> {
    /// Whether the export writes the rows of a list table and not its fallback.
    rows: bool,
    /// File 0 is the top-level document.
    files: Vec<File<'r, 'a>>,
    /// The file of each expanded include, by its address.
    included: AddrMap<usize, usize>,
    /// The definitions in document order. One in an include below a duplicate definition has the address of the note
    /// that the duplicate repeats; it is written only where a reference reaches it.
    definitions: Vec<(&'r Node<'a>, Option<usize>)>,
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
    fn new(rows: bool) -> Self {
        Self {
            rows,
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
            if lost.is_none() {
                let file = self.file_of.get(&inner(note)).copied().unwrap_or(0);
                self.enqueue(note, file);
            }
        }
        self.walk_queue();
        for (note, lost) in definitions {
            match lost {
                Some(first) if !self.queued.contains(&note.payload_addr()) => {
                    self.duplicates.push((inner(note), first));
                }
                _ if !referenced.contains(&inner(note)) => order.push(note),
                _ => {}
            }
        }
        order.retain(|note| matches!(note, Node::Footnote(_)));
        let mut labels = labels_of(&order);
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
        let mut pending: Vec<_> = top.iter().rev().map(|n| (n, (0, None))).collect();
        while let Some((node, (mut file, mut lost))) = pending.pop() {
            match node {
                Node::Text(_) => continue,
                Node::Footnote(x) => {
                    if self.file_of.contains_key(&inner(node)) {
                        self.definitions.push((node, lost));
                    } else if lost.is_none() {
                        let first = self.files.get(file).and_then(|file| file.notes.get(x.key));
                        lost = first.map(|note| inner(note));
                    }
                }
                Node::Include(x) => {
                    if let Some(children) = x.children.as_deref() {
                        file = self.file(children, Some(file));
                        self.included.insert(node.payload_addr(), file);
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
        let lists = written(node, self.rows);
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
fn labels_of(order: &[&Node<'_>]) -> AddrMap<usize, String> {
    let key = |note: &Node<'_>| match note {
        Node::Footnote(x) => x.key.to_string(),
        _ => String::new(),
    };
    let mut taken: HashSet<String> = order.iter().map(|note| key(note)).collect();
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut labels = AddrMap::default();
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
        labels.insert(inner(note), label);
    }
    labels
}
