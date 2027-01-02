//! The blocks of expanded includes in their place (C2-N-075), and the file each of them stands in.

use super::Value;
use super::fragment_context::{FragmentContext, fragment_base};
use crate::view::JsonTree;
use std::cell::Cell;
use std::collections::HashMap;

/// The blocks of an expanded include, `None` for any other node.
pub(super) fn included_blocks<T: JsonTree>(node: &T) -> Option<&[T]> {
    if node.field("type").and_then(T::string) != Some("include") {
        return None;
    }
    node.field("children").and_then(T::items)
}

/// Blocks in document order, those of an expanded include in its place.
pub(super) struct InPlace<'a, T> {
    open: Vec<std::slice::Iter<'a, T>>,
}

impl<'a, T: JsonTree> Iterator for InPlace<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<&'a T> {
        loop {
            let Some(node) = self.open.last_mut()?.next() else {
                self.open.pop();
                continue;
            };
            match included_blocks(node) {
                Some(blocks) => self.open.push(blocks.iter()),
                None => return Some(node),
            }
        }
    }
}

pub(super) fn in_place<T: JsonTree>(nodes: &[T]) -> InPlace<'_, T> {
    InPlace {
        open: vec![nodes.iter()],
    }
}

/// An included file: the include that reads it, with its definitions, and the file around it.
struct File {
    context: FragmentContext,
    around: Option<usize>,
}

/// The included files of one tree.
#[derive(Default)]
pub(super) struct Files {
    list: Vec<File>,
    /// The file of each block that stands directly in an expanded include, by address.
    of: HashMap<*const Value, usize>,
    /// The file of the paired block whose parts are compared now.
    current: Cell<Option<usize>>,
}

impl Files {
    pub(super) fn of(tree: &Value) -> Self {
        let mut files = Self::default();
        let mut pending = vec![(tree, None)];
        while let Some((node, around)) = pending.pop() {
            let mut inside = around;
            if let Some(blocks) = included_blocks(node) {
                let file = files.list.len();
                inside = Some(file);
                files
                    .of
                    .extend(blocks.iter().map(|block| (std::ptr::from_ref(block), file)));
                files.list.push(File {
                    context: FragmentContext::new(fragment_base(node)),
                    around,
                });
            }
            if let Some(items) = node.as_array() {
                pending.extend(items.iter().map(|item| (item, inside)));
            } else if let Some(fields) = node.as_object() {
                let lists = fields
                    .values()
                    .filter(|value| value.is_array() || value.is_object());
                pending.extend(lists.map(|value| (value, inside)));
            }
        }
        files
    }

    /// Whether `node` stands directly in an expanded include.
    pub(super) fn holds(&self, node: &Value) -> bool {
        self.of.contains_key(&std::ptr::from_ref(node))
    }

    fn file(&self, node: &Value) -> Option<usize> {
        let own = self.of.get(&std::ptr::from_ref(node)).copied();
        own.or_else(|| self.current.get())
    }

    /// `part`, which stands for `node`, inside the includes that `node` came from, so that it resolves in the scope of its file (C2-N-054).
    pub(super) fn around(&self, node: &Value, part: Value) -> Value {
        let mut file = self.file(node).and_then(|at| self.list.get(at));
        let mut wrapped = part;
        while let Some(File { context, around }) = file {
            wrapped = context.around(wrapped);
            file = around.and_then(|at| self.list.get(at));
        }
        wrapped
    }

    /// Runs `body` with the parts of `block` read in the file of `block`.
    pub(super) fn within<T>(&self, block: &Value, body: impl FnOnce() -> T) -> T {
        let outer = self.current.replace(self.file(block));
        let out = body();
        self.current.set(outer);
        out
    }
}
