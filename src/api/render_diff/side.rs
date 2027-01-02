//! What the fragments of one side of a diff read besides their own nodes.

use super::copies::named_files;
use super::fragment_context::FragmentContext;
use super::includes::Files;
use super::{Tree, Value};
use crate::resolve::fragment::{self as resolution, Facts};
use crate::snippet::expand::fragment::{Carriers, Fragment, plain};
use crate::view::JsonTree;
use std::collections::HashSet;
use std::rc::Rc;

pub(super) struct Side {
    /// The definitions of the document.
    pub(super) base: FragmentContext,
    pub(super) files: Files,
    /// The files before the profile, which can write includes as text, where the tree holds copies that name them.
    pub(super) authored: Option<Files>,
    /// The whole-tree resolution.
    pub(super) facts: Option<Rc<Facts>>,
    pub(super) internal_positions: bool,
    /// The headings that the profile degraded, `None` without a profile.
    pub(super) hidden: Option<Rc<HashSet<String>>>,
    /// C2-H-215: what the snippet copies carry under `roundtrip`.
    pub(super) carriers: Option<Rc<Carriers>>,
}

impl Side {
    /// The document with `part`, which stands for `node`, and the definitions that `part` may read.
    pub(super) fn around<T: JsonTree>(&self, node: &T, part: Value) -> Value {
        let named = self.authored.as_ref().map(|_| named_files(&part));
        let authored = self.authored.as_ref().unwrap_or(&self.files);
        let named = named.unwrap_or_default();
        self.files.view(&self.base, authored, node, part, &named)
    }

    /// The places of the files that the copies in `node` name, each with those around it, among all files of the tree.
    pub(super) fn places<T: JsonTree>(&self, node: &T) -> Vec<usize> {
        let Some(authored) = &self.authored else {
            return Vec::new();
        };
        let named = named_files(node).into_iter();
        named.flat_map(|number| authored.named(number)).collect()
    }

    /// The tree of `view`, and what its nodes carry. A deleted region has no roundtrip attributes.
    pub(super) fn tree(
        &self,
        view: Value,
        deleted: bool,
    ) -> Result<(Tree, Option<Fragment>), super::Error> {
        let Some(carriers) = &self.carriers else {
            return Ok((Tree::trusted_view(view, None)?, None));
        };
        let tree = Tree::trusted_view(plain(&view), None)?;
        let carried = (!deleted).then(|| carriers.fragment(&view, tree.document()));
        Ok((tree, carried))
    }

    /// The number of a caption mark, which renders as `#` outside its caption.
    pub(super) fn number<T: JsonTree>(&self, node: &T) -> Option<i64> {
        let mark = node.field("type").and_then(T::string) == Some("caption_number");
        let pos = node.field("pos").filter(|_| mark)?;
        let offset = |key| u32::try_from(pos.field(key)?.view().as_u64()?).ok();
        let facts = self.facts.as_ref()?;
        facts.number_at(offset("startOffset")?, offset("endOffset")?)
    }

    /// Runs `render` with the resolution of the whole tree.
    pub(super) fn resolved<T>(&self, render: impl FnOnce() -> T) -> T {
        Facts::scope(self.facts.as_ref(), self.internal_positions, || {
            resolution::profiled_scope(self.hidden.as_ref(), render)
        })
    }
}
