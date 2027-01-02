//! The files of copied titles in the fragments of a diff. A fragment holds one node, so it has neither the node that
//! names the file nor the include that the number means.

use super::{Tree, Value};
use crate::ast::owned::{Document, Node};
use crate::ast::preorder::{View, WalkMut};
use crate::resolve::files::{CONTENT, COPY_FILE, OWN, RESTORED, copy_number, name_file};
use crate::view::JsonTree;
use std::collections::HashSet;

fn holds_copies(doc: &Document) -> bool {
    let mut names = doc.extensions.iter().flatten();
    names.any(|extension| extension.name == COPY_FILE)
}

/// Names the file on each copied node that looks a key up.
pub(super) fn name_files(mut tree: Tree) -> Tree {
    if holds_copies(tree.document()) {
        tree.document.with_mut(|document| {
            name_inside(&mut document.children);
        });
        tree.json = std::sync::OnceLock::new();
    }
    tree
}

/// Takes out the includes that only resolve copies, which a profile would write as text. `doc` is the value of `tree`.
pub(super) fn drop_restored(doc: &mut Value, tree: &Tree) {
    if !holds_copies(tree.document()) {
        return;
    }
    let mut open = vec![doc];
    while let Some(value) = open.pop() {
        if !value.is_array() {
            let fields = value.as_object_mut().into_iter();
            open.extend(fields.flat_map(|fields| fields.values_mut()));
        } else if let Some(list) = value.as_array_mut() {
            list.retain(|node| {
                super::kind(node) != "include" || copy_number(node.get("data"), RESTORED).is_none()
            });
            open.extend(list);
        }
    }
}

fn name_inside(nodes: &mut [Node]) {
    let mut walk = WalkMut::new(nodes, None);
    while let Some((node, file)) = walk.next() {
        let own = copy_number(node.data(), OWN);
        let content = copy_number(node.data(), CONTENT);
        let file = own.or(file);
        if let (None, Some(file)) = (own, file) {
            match node {
                Node::Link(x) => name_file(&mut x.data, OWN, file),
                Node::Image(x) => name_file(&mut x.data, OWN, file),
                Node::Abbreviation(x) => name_file(&mut x.data, OWN, file),
                Node::FootnoteRef(x) => name_file(&mut x.data, OWN, file),
                _ => {}
            }
        }
        // An include brings its own file along.
        let whole = matches!(node, Node::Include(include) if include.children.is_some());
        let inside = content.or(file).filter(|_| !whole);
        walk.enter(node, View::All, &inside);
    }
}

/// The numbers of the files that the copies in `part` name, each once.
pub(super) fn named_files<T: JsonTree>(part: &T) -> Vec<usize> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    let mut open = vec![part];
    while let Some(value) = open.pop() {
        let data = value.field("data");
        let files = [OWN, CONTENT].map(|field| data.and_then(|data| file_number(data, field)));
        found.extend(
            files
                .into_iter()
                .flatten()
                .filter(|file| seen.insert(*file)),
        );
        open.extend(value.items().into_iter().flatten());
        open.extend(
            value
                .entries()
                .into_iter()
                .flatten()
                .map(|(_, value)| value),
        );
    }
    found
}

/// The number in a field of [`COPY_FILE`].
pub(super) fn file_number<T: JsonTree>(data: &T, field: &str) -> Option<usize> {
    let number = data.field(COPY_FILE)?.field(field)?.view().as_u64()?;
    usize::try_from(number).ok()
}
