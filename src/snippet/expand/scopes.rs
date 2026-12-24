//! What each file of the expanded tree defines for a source text read again
//! in a copy: its own definitions, then those of the files around it (C2-N-054, C2-N-092).

use super::Entry;
use crate::ast::Node;
use crate::hash::AddrMap;
use crate::write::{Definition, SourceScope};
use std::cell::{LazyCell, OnceCell};

/// The include that read a file, by [`Node::payload_addr`]; the top-level document has [`TOP`].
type FileId = usize;
const TOP: FileId = 0;

/// The scope of one file, built when the first text is read in it.
pub(super) type FileScope<'s> = LazyCell<SourceScope, Box<dyn FnOnce() -> SourceScope + 's>>;

#[derive(Default)]
struct File {
    /// The including file, `None` for the top-level document.
    parent: Option<FileId>,
    definitions: Vec<Definition>,
    /// The snippets of the file whose core copies are not made yet, as places in the registry.
    entries: Vec<usize>,
}

pub(super) struct Scopes {
    files: AddrMap<FileId, File>,
    top: OnceCell<SourceScope>,
}

impl Scopes {
    pub(super) fn collect(nodes: &[Node<'_>], entries: &[Entry]) -> Self {
        let mut files: AddrMap<FileId, File> = AddrMap::default();
        let mut walk = crate::resolve::walk::Slots::new(nodes, TOP);
        while let Some((node, file)) = walk.next() {
            if let Some(definition) = Definition::of_arena(node) {
                files.entry(file).or_default().definitions.push(definition);
            }
            let mut inner = file;
            if let Node::Include(_) = node {
                inner = node.payload_addr();
                files.entry(inner).or_default().parent = Some(file);
            }
            walk.descend(node, inner);
        }
        for (index, entry) in entries.iter().enumerate() {
            files.entry(entry.include).or_default().entries.push(index);
        }
        Self { files, top: OnceCell::new() }
    }

    /// The snippets of the file of `include`, once: a later call gives none.
    pub(super) fn take_entries(&mut self, include: FileId) -> Vec<usize> {
        let file = self.files.get_mut(&include);
        file.map(|file| std::mem::take(&mut file.entries)).unwrap_or_default()
    }

    /// What a text in the file of `include` sees. Only the scope of the top-level document is
    /// kept: a merged scope per include would hold its definitions once for each of them.
    pub(super) fn of(&self, include: FileId) -> FileScope<'_> {
        LazyCell::new(Box::new(move || self.merged(include)))
    }

    fn merged(&self, include: FileId) -> SourceScope {
        let mut inner = Vec::new();
        let mut at = include;
        while at != TOP {
            let Some(file) = self.files.get(&at) else { break };
            inner.push(file);
            at = file.parent.unwrap_or(TOP);
        }
        let top = self.top.get_or_init(|| {
            let file = self.files.get(&TOP);
            SourceScope::new(file.into_iter().flat_map(|file| file.definitions.iter().cloned()))
        });
        inner.into_iter().rev().fold(top.clone(), |scope, file| {
            if file.definitions.is_empty() { scope } else { scope.with(file.definitions.iter().cloned()) }
        })
    }
}
