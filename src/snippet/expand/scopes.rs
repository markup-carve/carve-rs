//! What each file of the expanded tree defines for a source text read again
//! in a copy: its own definitions, then those of the files around it (C2-N-054, C2-N-092).

use crate::ast::Node;
use crate::hash::AddrMap;
use crate::inline::KeyLayers;
use crate::write::Definition;
use std::collections::{HashMap, HashSet};

/// The include that read a file, by [`Node::payload_addr`]; the top-level document has [`TOP`].
type FileId = usize;
const TOP: FileId = 0;

#[derive(Default)]
struct File {
    /// The including file, `None` for the top-level document.
    parent: Option<FileId>,
    links: HashSet<String>,
    terms: HashMap<String, String>,
}

pub(super) struct Scopes {
    files: AddrMap<FileId, File>,
}

/// One file with the files around it.
#[derive(Clone, Copy)]
pub(super) struct FileScope<'s> {
    scopes: &'s Scopes,
    file: FileId,
}

impl Scopes {
    pub(super) fn collect(nodes: &[Node<'_>]) -> Self {
        let mut files: AddrMap<FileId, File> = AddrMap::default();
        let mut walk = crate::resolve::walk::Slots::new(nodes, TOP);
        while let Some((node, file)) = walk.next() {
            if let Some(definition) = Definition::of_arena(node) {
                files.entry(file).or_default().define(definition);
            }
            let mut inner = file;
            if let Node::Include(_) = node {
                inner = node.payload_addr();
                files.entry(inner).or_default().parent = Some(file);
            }
            walk.descend(node, inner);
        }
        Self { files }
    }

    /// The scope of the file that `include` read; 0 is the top-level document.
    pub(super) fn of(&self, include: FileId) -> FileScope<'_> {
        FileScope { scopes: self, file: include }
    }
}

impl File {
    /// The first definition of a term wins (C2-B-085).
    fn define(&mut self, definition: Definition) {
        match definition {
            Definition::Link(key) => {
                self.links.insert(key);
            }
            Definition::Term(term, expansion) => {
                self.terms.entry(term).or_insert(expansion);
            }
        }
    }
}

impl<'s> FileScope<'s> {
    /// The file, then the files around it outward.
    fn files(self) -> impl Iterator<Item = &'s File> + Clone {
        let get = move |id| self.scopes.files.get(&id);
        std::iter::successors(get(self.file), move |file| file.parent.and_then(get))
    }

    /// Runs `read` with the link keys of each file and the terms, sorted, that are words of
    /// `text`. Merging the definitions of the files would copy the outer ones for each include.
    pub(super) fn read<R>(
        self,
        text: &str,
        read: impl FnOnce(KeyLayers<'_>, &[(String, String)]) -> R,
    ) -> R {
        let links: Vec<_> = self.files().map(|f| &f.links).filter(|l| !l.is_empty()).collect();
        // C2-B-084: a term is a run of ASCII letters and digits.
        let mut words: Vec<_> = text.split(|c: char| !c.is_ascii_alphanumeric()).collect();
        words.sort_unstable();
        words.dedup();
        let term = |word: &str| self.files().find_map(|f| f.terms.get_key_value(word));
        let terms: Vec<_> = words
            .into_iter()
            .filter_map(term)
            .map(|(term, expansion)| (term.clone(), expansion.clone()))
            .collect();
        read(&links, &terms)
    }
}
