//! What each file of the expanded tree defines for a source text read again
//! in a copy: its own definitions, then those of the files around it (C2-N-054, C2-N-092).

use crate::ast::Node;
use crate::hash::AddrMap;
use crate::write::{Definition, SourceScope};

/// The include that read a file, by [`Node::payload_addr`]; the top-level document has [`TOP`].
type FileId = usize;
const TOP: FileId = 0;

#[derive(Default)]
struct File {
    /// The including file, `None` for the top-level document.
    parent: Option<FileId>,
    definitions: Vec<Definition>,
    /// Made at the first copy that needs it, from `definitions`.
    scope: Option<SourceScope>,
}

pub(super) struct Scopes {
    files: AddrMap<FileId, File>,
}

impl Scopes {
    pub(super) fn collect(nodes: &[Node<'_>]) -> Self {
        let mut files: AddrMap<FileId, File> = AddrMap::default();
        files.insert(TOP, File::default());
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
        Self { files }
    }

    /// What a text in the file that `include` read sees; 0 is the top-level document.
    pub(super) fn of(&mut self, include: FileId) -> SourceScope {
        let mut missing = Vec::new();
        let mut scope = SourceScope::default();
        let mut at = Some(include);
        while let Some(id) = at {
            let Some(file) = self.files.get(&id) else { break };
            if let Some(known) = &file.scope {
                scope = known.clone();
                break;
            }
            missing.push(id);
            at = file.parent;
        }
        for id in missing.into_iter().rev() {
            if let Some(file) = self.files.get_mut(&id) {
                scope = scope.with(std::mem::take(&mut file.definitions));
                file.scope = Some(scope.clone());
            }
        }
        scope
    }
}
