//! The written lines of the divs inside a claimed div, so that a nest of claims is written once and not once per
//! level (C2-X-026).

use super::entry::Spelled;
use super::node::{children, classes, for_each_slot, has, is_inline_parent, kind, pos_field, text};
use super::scope::SourceScope;
use super::state::Writer;
use crate::ast::NodeKind;
use crate::tables::BLOCK_DEPTH;
use crate::view::{Arr, V};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

/// Whether a block below `node` is written as it is alone, but for a prefix on each line. In a hard-break block a
/// hard break is a bare line end.
fn writes_plain(node: V<'_>) -> bool {
    matches!(
        kind(node),
        NodeKind::Div
            | NodeKind::Admonition
            | NodeKind::Directive
            | NodeKind::FigureGroup
            | NodeKind::List
            | NodeKind::ListItem
            | NodeKind::BlockQuote
            | NodeKind::DefinitionList
            | NodeKind::DefinitionDescription
    ) && !classes(node).contains(&super::blocks::HARD_BREAKS_CLASS)
}

fn child_lists(node: V<'_>) -> Vec<Arr<'_>> {
    let mut lists = Vec::new();
    for_each_slot(node, false, &mut |nodes, _, _| lists.push(nodes));
    lists
}

/// Whether the spelling of `node` can depend on what stands around it: a mark in a text takes a backslash only where
/// something reads it, a comment can leave the fences around it open, and a keyed reference can have its target
/// outside the div.
fn reads_context(node: V<'_>) -> bool {
    match kind(node) {
        NodeKind::Text => {
            let text = text(node);
            text.starts_with('-')
                || text
                    .bytes()
                    .any(|b| b.is_ascii_punctuation() && !b",.;?()'-".contains(&b))
        }
        NodeKind::Link | NodeKind::Image => has(node, "key"),
        NodeKind::Comment => true,
        _ => false,
    }
}

/// The levels a list opens: itself and its item.
const LIST_LEVELS: usize = 2;

/// The divs inside a claimed div whose lines its own lines give.
#[derive(Default)]
struct Reusable {
    starts: HashSet<usize>,
    /// Near the depth cap (C2-B-190) a marker opens nothing, so text there is spelled without the escapes it needs in
    /// a div written alone.
    capped: bool,
}

impl Reusable {
    fn of(root: V<'_>) -> Self {
        let mut found = Self::default();
        found.visit(root, 1, true);
        if found.capped {
            found.starts.clear();
        }
        found
    }

    /// Visits `node`, and tells whether a spelling at or below it depends on its context.
    fn visit(&mut self, node: V<'_>, level: usize, outer_plain: bool) -> bool {
        let inline = is_inline_parent(node);
        if !inline && level + LIST_LEVELS > BLOCK_DEPTH && writes_plain(node) {
            self.capped = true;
        }
        if self.capped {
            return true;
        }
        let plain = outer_plain && !inline && writes_plain(node);
        let mut depends = reads_context(node);
        for child in child_lists(node).into_iter().flat_map(Arr::iter) {
            let child_depends = self.visit(child, level + 1, plain);
            if plain
                && !child_depends
                && kind(child) == NodeKind::Div
                && let Some((start, _)) = child.offsets()
            {
                self.starts.insert(start);
            }
            depends |= child_depends;
        }
        depends
    }
}

/// A block of the claimed tree, the block read back from its lines, and the prefix of the container around it.
struct Placed<'o, 'r> {
    own: V<'o>,
    read: V<'r>,
    prefix: String,
}

impl Placed<'_, '_> {
    /// The prefix of the lines of the block.
    fn block_prefix(&self) -> String {
        let column = pos_field(self.read, "startColumn").and_then(|at| usize::try_from(at).ok());
        let width = column.unwrap_or(1).saturating_sub(1);
        format!("{:<width$}", self.prefix)
    }

    /// The numbers of the first and the last line of the block, from zero.
    fn line_range(&self) -> Option<(usize, usize)> {
        let line = |field| {
            usize::try_from(pos_field(self.read, field)?)
                .ok()?
                .checked_sub(1)
        };
        Some((line("startLine")?, line("endLine")?))
    }

    /// The prefix of the lines inside the block: a quote in its marker form adds a marker, one in a fence does not.
    fn inner_prefix(&self, lines: &[&str]) -> String {
        let own = self.block_prefix();
        let marked = kind(self.read) == NodeKind::BlockQuote
            && self
                .line_range()
                .and_then(|(_, last)| lines.get(last)?.get(own.len()..))
                .is_some_and(|line| line.starts_with('>'));
        if marked { own + "> " } else { own }
    }

    /// The blocks below this one whose types read back.
    fn children(&self, lines: &[&str]) -> Vec<Self> {
        let prefix = self.inner_prefix(lines);
        let lists = child_lists(self.own)
            .into_iter()
            .zip(child_lists(self.read));
        lists
            .filter(|(own, read)| own.len() == read.len())
            .flat_map(|(own, read)| own.iter().zip(read.iter()))
            .filter(|(own, read)| kind(*own) == kind(*read))
            .map(|(own, read)| Self {
                own,
                read,
                prefix: prefix.clone(),
            })
            .collect()
    }

    /// Whether a line below the content closes the div. A comment that ends an item leaves the fences in it open.
    fn is_closed(&self) -> bool {
        let last = |node| pos_field(node, "endLine");
        let lists = child_lists(self.read);
        let content = lists.into_iter().flat_map(Arr::iter).filter_map(last);
        last(self.read) > content.max().max(pos_field(self.read, "startLine"))
    }
}

/// The lines of a div inside the text of a written one, and the file the div stands in. The held occurrence keeps its
/// address from being used again.
struct Kept {
    occurrence: Arc<()>,
    file: Option<String>,
    written: Rc<str>,
    prefix: String,
    first: usize,
    last: usize,
}

impl Kept {
    /// The lines without the prefix of their container, or `None` where one does not hold it.
    fn text(&self) -> Option<String> {
        let mut lines = self.written.split('\n').skip(self.first);
        // The marker of an item can stand before the first line.
        let mut own = lines.next()?.get(self.prefix.len()..)?.to_owned();
        for line in lines.take(self.last - self.first) {
            own.push('\n');
            match line.strip_prefix(self.prefix.as_str()) {
                Some(rest) => own.push_str(rest),
                None if line == self.prefix.trim_end() => {}
                None => return None,
            }
        }
        Some(own)
    }
}

/// The occurrence of the file a div stands in, and its start offset.
type Place = (*const (), usize);

fn place(node: V<'_>, scope: &SourceScope) -> Option<Place> {
    Some((Arc::as_ptr(&scope.occurrence), node.offsets()?.0))
}

fn file(node: V<'_>) -> Option<&str> {
    node.at("pos").at("file").as_str()
}

/// The spellings the writes of one claim pass gave for the divs inside the written ones.
#[derive(Default)]
pub(crate) struct ClaimLines {
    known: HashMap<Place, Kept>,
}

impl ClaimLines {
    /// The spelling of the claimed div `node`, by `write` unless a div around it was written before.
    pub(crate) fn of(
        &mut self,
        node: V<'_>,
        scope: &SourceScope,
        write: impl FnOnce() -> Option<Spelled>,
    ) -> Option<Rc<str>> {
        if let Some(text) = self.kept(node, scope) {
            return Some(text.into());
        }
        let Spelled { text, settled, .. } = write()?;
        let text: Rc<str> = text.into();
        if settled {
            let inner = Reusable::of(node).starts;
            if !inner.is_empty() {
                self.keep_inner(node, scope, &text, &inner);
            }
        }
        Some(text)
    }

    /// Drops every spelling: a host claim can change the nodes it is given.
    pub(crate) fn clear(&mut self) {
        self.known.clear();
    }

    fn kept(&self, node: V<'_>, scope: &SourceScope) -> Option<String> {
        let kept = self.known.get(&place(node, scope)?)?;
        (Arc::ptr_eq(&kept.occurrence, &scope.occurrence) && kept.file.as_deref() == file(node))
            .then(|| kept.text())
            .flatten()
    }

    fn keep_inner(
        &mut self,
        node: V<'_>,
        scope: &SourceScope,
        text: &Rc<str>,
        inner: &HashSet<usize>,
    ) {
        let arena = crate::Arena::for_input(text);
        let source = crate::source::Source::new(text);
        let events = crate::block::scan(&source).events;
        let written = crate::tree::build(&source, &arena, events, &[]);
        let Some(root) = children(V::Doc(&written)).single() else {
            return;
        };
        let lines: Vec<&str> = text.split('\n').collect();
        let mut pending = vec![Placed {
            own: node,
            read: root,
            prefix: String::new(),
        }];
        while let Some(placed) = pending.pop() {
            if !writes_plain(placed.own) {
                continue;
            }
            let blocks = placed.children(&lines);
            for div in blocks.iter().filter(|b| kind(b.own) == NodeKind::Div) {
                if place(div.own, scope).is_some_and(|(_, start)| inner.contains(&start)) {
                    self.keep(div, scope, text);
                }
            }
            pending.extend(blocks);
        }
    }

    fn keep(&mut self, div: &Placed<'_, '_>, scope: &SourceScope, text: &Rc<str>) {
        if !div.is_closed() {
            return;
        }
        let (Some(place), Some((first, last))) = (place(div.own, scope), div.line_range()) else {
            return;
        };
        let kept = Kept {
            occurrence: Arc::clone(&scope.occurrence),
            file: file(div.own).map(str::to_owned),
            written: Rc::clone(text),
            prefix: div.block_prefix(),
            first,
            last,
        };
        self.known.insert(place, kept);
    }
}

/// [`CLASS_BREAKS`](super::inline::CLASS_BREAKS) for the content of `node`. Only a claim asks for it: elsewhere a hard
/// break in the class form keeps its backslash (C2-W-079).
pub(super) fn class_breaks(w: &Writer<'_>, node: V<'_>) -> u32 {
    if w.origin == super::Origin::ClaimInput
        && classes(node).contains(&super::blocks::HARD_BREAKS_CLASS)
    {
        super::inline::CLASS_BREAKS
    } else {
        0
    }
}
