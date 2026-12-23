//! The written lines of the divs inside a claimed div, so that a nest of claims is written once and not once per
//! level (C2-X-026).

use super::entry::Spelled;
use super::node::{children, classes, for_each_slot, is_inline_parent, kind, pos_field};
use super::scope::SourceScope;
use crate::ast::NodeKind;
use crate::tables::BLOCK_DEPTH;
use crate::view::{Arr, V};
use crate::write::grammar;
use std::collections::HashMap;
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

/// Whether the lines of `root` give those of a div inside it. At the depth cap (C2-B-190) nothing opens, so text
/// there is spelled without the escapes it needs in a div written alone.
fn gives_inner_lines(root: V<'_>) -> bool {
    let mut found = false;
    let mut pending = vec![(root, 1, true)];
    while let Some((node, level, outer_plain)) = pending.pop() {
        if is_inline_parent(node) {
            continue;
        }
        if level >= BLOCK_DEPTH {
            return false;
        }
        let plain = outer_plain && writes_plain(node);
        for child in child_lists(node).into_iter().flat_map(Arr::iter) {
            found |= plain && kind(child) == NodeKind::Div;
            pending.push((child, level + 1, plain));
        }
    }
    found
}

/// Whether the last line closes the div. A comment that ends an item leaves the fences in it open.
fn is_closed(lines: &[&str]) -> bool {
    let opener = lines
        .iter()
        .find(|line| line.starts_with(grammar::DIV_FENCE.prefix));
    opener.is_some_and(|opener| {
        let title = opener.trim_start_matches(char::from(grammar::DIV_FENCE.mark));
        lines.last().copied() == opener.strip_suffix(title)
    })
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

    /// The lines of the block without the prefix of its container, or `None` where one does not hold it or the
    /// closer is left out.
    fn text(&self, lines: &[&str]) -> Option<String> {
        let (first, last) = self.line_range()?;
        let prefix = self.block_prefix();
        let blank = prefix.trim_end();
        // The marker of an item can stand before the first line.
        let mut own = vec![lines.get(first)?.get(prefix.len()..)?];
        for line in lines.get(first + 1..=last)? {
            own.push(match line.strip_prefix(prefix.as_str()) {
                Some(rest) => rest,
                None if *line == blank => "",
                None => return None,
            });
        }
        is_closed(&own).then(|| own.join("\n"))
    }
}

/// The spelling of a div, the occurrence of the file it stands in and that file.
struct Kept {
    occurrence: Arc<()>,
    file: Option<String>,
    text: Rc<str>,
}

impl Kept {
    fn is_of(&self, node: V<'_>, scope: &SourceScope) -> bool {
        Arc::ptr_eq(&self.occurrence, &scope.occurrence)
            && self.file.as_deref() == node.at("pos").at("file").as_str()
    }
}

/// The spellings the writes of one claim pass gave for the divs inside the written ones.
#[derive(Default)]
pub(crate) struct ClaimLines {
    /// By the start offset of the div.
    known: HashMap<usize, Vec<Kept>>,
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
            return Some(text);
        }
        let Spelled { text, settled, .. } = write()?;
        if settled && gives_inner_lines(node) {
            self.keep_inner(node, scope, &text);
        }
        Some(text.into())
    }

    /// Drops every spelling: a host claim can change the nodes it is given.
    pub(crate) fn clear(&mut self) {
        self.known.clear();
    }

    fn kept(&self, node: V<'_>, scope: &SourceScope) -> Option<Rc<str>> {
        let (start, _) = node.offsets()?;
        let found = self
            .known
            .get(&start)?
            .iter()
            .find(|k| k.is_of(node, scope));
        found.map(|k| Rc::clone(&k.text))
    }

    fn keep_inner(&mut self, node: V<'_>, scope: &SourceScope, text: &str) {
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
            if writes_plain(placed.own) {
                let inner = placed.children(&lines);
                for div in inner.iter().filter(|p| kind(p.own) == NodeKind::Div) {
                    self.keep(div, scope, &lines);
                }
                pending.extend(inner);
            }
        }
    }

    fn keep(&mut self, div: &Placed<'_, '_>, scope: &SourceScope, lines: &[&str]) {
        let Some((start, _)) = div.own.offsets() else {
            return;
        };
        let Some(text) = div.text(lines) else {
            return;
        };
        let keys = self.known.entry(start).or_default();
        keys.retain(|key| !key.is_of(div.own, scope));
        keys.push(Kept {
            occurrence: Arc::clone(&scope.occurrence),
            file: div.own.at("pos").at("file").as_str().map(str::to_owned),
            text: text.into(),
        });
    }
}
