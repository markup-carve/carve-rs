//! C2-W-059, C2-B-135: in a line of a line block `%%` is text, so a line comment has no spelling there. It leaves the
//! tree before the write, so the nodes beside it are written as in a tree without it. Only the comments that end a line
//! with other content in a container stay, which the writer keeps as lazy lines (C2-B-024).

use super::facts;
use super::grammar::delimiter;
use super::inline::is_line_comment;
use super::located::{in_document_order, loss_entry};
use super::node::{children, for_each_slot, kind, list, pointer, s, span, text, ty};
use super::trim::moved_layout;
use super::{Settings, Value};
use crate::api::{ByteRange, Entry};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use std::collections::{HashMap, HashSet};

/// Whether the line `nodes` holds comments and nothing else but empty texts, which are no loss of their own there.
fn is_emptied(nodes: Arr<'_>) -> bool {
    let is_empty = |node| plain_value(node).is_some_and(str::is_empty);
    nodes.iter().any(is_line_comment)
        && (nodes.iter()).all(|node| is_line_comment(node) || is_empty(node))
}

/// What a tree without these comments holds, by the paths of the supplied tree.
#[derive(Default)]
pub(crate) struct LineBlockComments {
    /// The steps below each changed list to the nodes it holds in the copy.
    lists: HashMap<String, Vec<String>>,
    /// The comments that move behind the unmarked node they end.
    moved: HashSet<String>,
    /// The length that is left of each text whose blanks end a line in front of a lazy one.
    trimmed: HashMap<String, usize>,
    losses: Vec<Entry>,
    /// The extensions that are written as their fallback, although they have a source.
    refused: HashSet<String>,
}

/// Whether `node` is a container whose lines have a prefix, so that a line without it is not theirs.
fn is_prefixed(node: V<'_>) -> bool {
    matches!(
        kind(node),
        NodeKind::BlockQuote
            | NodeKind::ListItem
            | NodeKind::DefinitionDescription
            | NodeKind::Footnote
    )
}

/// The value of a text whose blanks at the end of a line are dropped (C2-W-151).
fn plain_value(node: V<'_>) -> Option<&str> {
    let fields = ["attrs", "data", "lang", "dir", "metadata"];
    let plain = kind(node) == NodeKind::Text && fields.iter().all(|f| node.get(f).is_none());
    plain.then(|| text(node))
}

/// A node with its index in its list.
type Step<'t> = (usize, V<'t>);

fn numbered(nodes: Arr<'_>) -> impl DoubleEndedIterator<Item = Step<'_>> + ExactSizeIterator {
    (0..nodes.len()).zip(nodes)
}

fn is_blank(value: &str) -> bool {
    value.trim_matches([' ', '\t']).is_empty()
}

/// Whether `node` is a mark that is not written without content (C2-W-116).
fn is_bare_mark(node: V<'_>) -> bool {
    delimiter(kind(node)).is_some() && node.get("attrs").is_none() && node.get("lang").is_none()
}

/// `inline::edges::writes_nothing` of a node in a mark, without its comments.
fn leaves_nothing(node: V<'_>) -> bool {
    match kind(node) {
        NodeKind::Text => text(node).is_empty(),
        NodeKind::SmallCaps => children(node).iter().all(leaves_nothing),
        _ => is_line_comment(node),
    }
}

/// Whether the writer passes `node` to find the break that ends a line, once its comments are gone.
fn is_skipped(node: V<'_>) -> bool {
    let is_empty_mark = is_bare_mark(node) && children(node).iter().all(leaves_nothing);
    let is_caps = kind(node) == NodeKind::SmallCaps && children(node).iter().all(is_skipped);
    is_empty_mark || is_caps || leaves_nothing(node)
}

/// Whether a line comment behind `node` is a lazy line without a change to `node`. A quick test: `false` decides nothing.
fn is_solid(node: V<'_>, in_caps: bool) -> bool {
    match kind(node) {
        NodeKind::Text => {
            let value = text(node);
            let content = value.trim_end_matches([' ', '\t']);
            let is_trimmed = in_caps && content.len() < value.len();
            !(content.is_empty() || content.ends_with('\n') || is_trimmed)
        }
        NodeKind::SmallCaps => {
            let is_empty = |node: &V<'_>| plain_value(*node).is_some_and(str::is_empty);
            let last = children(node).iter().rev().find(|node| !is_empty(node));
            last.is_some_and(|last| is_solid(last, true))
        }
        NodeKind::Code | NodeKind::Link | NodeKind::Image => true,
        _ => is_bare_mark(node) && !children(node).iter().all(leaves_nothing),
    }
}

/// Whether the line `nodes` holds no line comment but the lazy ones at its end, so nothing changes.
fn is_settled(nodes: Arr<'_>, contained: bool) -> bool {
    let end = nodes.iter().rposition(|node| !is_line_comment(node));
    let end = end.map_or(0, |at| at + 1);
    let head = || numbered(nodes).take(end).map(|(_, node)| node);
    let is_lazy = || contained && head().next_back().is_some_and(|last| is_solid(last, false));
    (end == nodes.len() || is_lazy()) && !head().any(holds_line_comment)
}

fn holds_line_comment(node: V<'_>) -> bool {
    let mut holds = is_line_comment(node);
    if !holds && kind(node) != NodeKind::Text {
        for_each_slot(node, false, &mut |nodes, _, _| {
            holds = holds || nodes.iter().any(holds_line_comment);
        });
    }
    holds
}

impl LineBlockComments {
    /// [`LineBlockComments::of`] of a tree whose sources all read back.
    pub(crate) fn in_tree(doc: V<'_>) -> Option<Self> {
        Self::of(doc, HashSet::new())
    }

    /// What changes in `doc`, or `None` where no comment leaves its place.
    /// `refused` holds the extensions with a source that does not read back, by path.
    fn of(doc: V<'_>, refused: HashSet<String>) -> Option<Self> {
        let mut found = Self {
            refused,
            ..Self::default()
        };
        found.blocks(doc, "", false);
        (!found.lists.is_empty() || !found.trimmed.is_empty()).then_some(found)
    }

    /// Where the comments, the blanks and the nodes without a source that end the list `nodes` at `slot` start.
    fn content_end(&self, nodes: Arr<'_>, slot: &str) -> usize {
        let passed = |(at, node): &Step<'_>| {
            plain_value(*node).is_some_and(is_blank)
                || self.writes_nothing(*node, &format!("{slot}/{at}"))
        };
        nodes.len() - numbered(nodes).rev().take_while(passed).count()
    }

    /// Whether the last line that is written of the list `nodes` at `slot` is empty, or `None` where nothing is written.
    /// A line below an empty one is not lazy. `host` is the unmarked node that holds the list, an extension before others.
    fn ends_in_empty_line(
        &self,
        nodes: Arr<'_>,
        slot: &str,
        host: Option<NodeKind>,
    ) -> Option<bool> {
        let in_extension = host == Some(NodeKind::InlineExtension);
        // The writer keeps the backslash of a break before these only where it finds them in the line itself, and no
        // backslash of a break that ends a fallback.
        let mut is_behind = false;
        for (at, node) in numbered(nodes).rev() {
            let path = format!("{slot}/{at}");
            let value = plain_value(node).map(|value| value.trim_end_matches([' ', '\t']));
            if is_line_comment(node) || value.is_some_and(str::is_empty) {
                continue;
            }
            if kind(node) == NodeKind::HardBreak {
                return Some(is_behind || in_extension);
            }
            let is_nothing = self.writes_nothing(node, &path);
            if !is_nothing && !self.is_unmarked(node, &path) {
                let is_break = kind(node) == NodeKind::SoftBreak;
                return Some(is_break || value.is_some_and(|value| value.ends_with('\n')));
            }
            let lists = self.written_lists(node, &path);
            let inner = lists.last().filter(|_| !is_nothing);
            let ends = inner.and_then(|(inner, step)| {
                let host = if in_extension { host } else { Some(kind(node)) };
                self.ends_in_empty_line(*inner, &format!("{path}/{step}"), host)
            });
            if ends.is_some() {
                return ends;
            }
            is_behind = is_behind || host.is_some() || !is_skipped(node);
        }
        None
    }

    /// Whether nothing is left to write of the node at `path` without its comments: a mark without content, or an
    /// unmarked node of such.
    fn writes_nothing(&self, node: V<'_>, path: &str) -> bool {
        if is_line_comment(node) {
            return true;
        }
        if let Some(value) = plain_value(node) {
            return value.is_empty();
        }
        if is_bare_mark(node) {
            return children(node).iter().all(leaves_nothing);
        }
        self.is_unmarked(node, path)
            && (self.written_lists(node, path).into_iter()).all(|(nodes, step)| {
                numbered(nodes)
                    .all(|(at, child)| self.writes_nothing(child, &format!("{path}/{step}/{at}")))
            })
    }

    /// C2-A-175: whether `node` is written as its content alone, so a comment at its end ends the line.
    fn is_unmarked(&self, node: V<'_>, path: &str) -> bool {
        match kind(node) {
            NodeKind::SmallCaps => true,
            NodeKind::InlineExtension => {
                s(node, "name").is_some_and(|name| name.contains('.'))
                    && (node.get("source").is_none() || self.refused.contains(path))
            }
            _ => false,
        }
    }

    /// The lists of the nodes that are written where `node` stands, each with the step to it.
    fn written_lists<'t>(&self, node: V<'t>, path: &str) -> Vec<(Arr<'t>, String)> {
        let own = match kind(node) {
            // C2-W-012: a caption and a cell hold the text of a block, not the block.
            NodeKind::Table | NodeKind::CitationGroup | NodeKind::Include => return Vec::new(),
            // The source of an extension stands for all of it, and one without a source is written as its fallback.
            NodeKind::BlockExtension | NodeKind::InlineExtension
                if node.get("source").is_some() && !self.refused.contains(path) =>
            {
                return Vec::new();
            }
            NodeKind::BlockExtension | NodeKind::InlineExtension => Some(
                list(node, "fallback")
                    .map_or("children", |_| "fallback")
                    .to_string(),
            ),
            _ => None,
        };
        let mut lists = Vec::new();
        for_each_slot(node, true, &mut |nodes, step, single| {
            let written = own.as_ref().map_or_else(
                || !step.starts_with("metadata") && step != "longDescription" && step != "short",
                |own| own == step,
            );
            if written && !single {
                lists.push((nodes, step.to_string()));
            }
        });
        lists
    }

    fn blocks(&mut self, node: V<'_>, path: &str, in_container: bool) {
        let contained = in_container || is_prefixed(node);
        for (nodes, step) in self.written_lists(node, path) {
            let slot = format!("{path}/{step}");
            if kind(node) == NodeKind::Line {
                self.line(nodes, slot, contained);
                continue;
            }
            for (at, child) in nodes.iter().enumerate() {
                self.blocks(child, &format!("{slot}/{at}"), contained);
            }
        }
    }

    fn line(&mut self, nodes: Arr<'_>, slot: String, contained: bool) {
        if is_settled(nodes, contained) {
            return;
        }
        let end = if contained {
            self.content_end(nodes, &slot)
        } else {
            0
        };
        let lazy = end > 0 && self.ends_in_empty_line(nodes, &slot, None) == Some(false);
        let (mut kept, late) = self.content(nodes, &slot, lazy);
        // The writer takes the blanks of a text that ends the content itself, where nothing else stays behind it.
        let last = end.checked_sub(1).and_then(|at| nodes.get(at));
        let is_text = last.is_some_and(|last| plain_value(last).is_some());
        let stay: HashSet<usize> = kept.iter().filter_map(|step| step.parse().ok()).collect();
        let ends = stay.iter().all(|at| *at < end);
        if !late.is_empty() && last.is_some() && !(is_text && ends) {
            self.trim_end(numbered(nodes).filter(|(at, _)| stay.contains(at)), &slot);
        }
        if is_emptied(nodes) {
            kept.clear();
        }
        for step in late.iter().filter(|step| step.contains('/')) {
            self.moved.insert(format!("{slot}/{step}"));
        }
        kept.extend(late);
        self.keep(nodes, slot, kept);
    }

    /// The steps to what stays of `nodes`, and apart from them to the comments at its end where they are `lazy` lines.
    fn content(&mut self, nodes: Arr<'_>, slot: &str, lazy: bool) -> (Vec<String>, Vec<String>) {
        let end = if lazy {
            self.content_end(nodes, slot)
        } else {
            nodes.len()
        };
        let (mut kept, mut late) = (Vec::with_capacity(nodes.len()), Vec::new());
        for (at, node) in nodes.iter().enumerate() {
            if is_line_comment(node) {
                if at < end {
                    self.lose(node, None, format!("{slot}/{at}"));
                } else {
                    late.push(at.to_string());
                }
            } else if at < end || late.is_empty() || plain_value(node).is_none_or(|v| !is_blank(v))
            {
                kept.push(at.to_string());
                let ends = lazy && at + 1 >= end;
                let inner = self.inside(node, &format!("{slot}/{at}"), ends);
                late.extend(inner.into_iter().map(|step| format!("{at}/{step}")));
            }
        }
        (kept, late)
    }

    /// Reads the lists of `node`. Returns the steps to the comments at the end of an unmarked one, which move behind it.
    fn inside(&mut self, node: V<'_>, path: &str, lazy: bool) -> Vec<String> {
        let mut moved = Vec::new();
        for (nodes, step) in self.written_lists(node, path) {
            let slot = format!("{path}/{step}");
            let (kept, late) = self.content(nodes, &slot, lazy && self.is_unmarked(node, path));
            moved.extend(late.into_iter().map(|below| format!("{step}/{below}")));
            self.keep(nodes, slot, kept);
        }
        moved
    }

    fn keep(&mut self, nodes: Arr<'_>, slot: String, kept: Vec<String>) {
        let same = kept.len() == nodes.len()
            && (kept.iter().enumerate()).all(|(at, step)| step.parse() == Ok(at));
        if !same {
            self.lists.insert(slot, kept);
        }
    }

    /// Takes the blanks that end `nodes` in front of a lazy line. Returns whether nothing is written for `nodes`.
    fn trim_end<'t>(
        &mut self,
        nodes: impl DoubleEndedIterator<Item = Step<'t>>,
        slot: &str,
    ) -> bool {
        let kept = self.kept(slot);
        for (at, node) in nodes.rev() {
            let path = format!("{slot}/{at}");
            let left = kept.as_ref().is_some_and(|kept| !kept.contains(&at));
            let is_empty = match plain_value(node) {
                _ if left || is_line_comment(node) => true,
                Some(value) => self.trim_text(node, value, path),
                None if self.is_unmarked(node, &path) => self
                    .written_lists(node, &path)
                    .into_iter()
                    .all(|(inner, step)| self.trim_end(numbered(inner), &format!("{path}/{step}"))),
                None => self.writes_nothing(node, &path),
            };
            if !is_empty {
                return false;
            }
        }
        true
    }

    fn trim_text(&mut self, node: V<'_>, value: &str, path: String) -> bool {
        let left = value.trim_end_matches([' ', '\t']).len();
        if left < value.len() {
            self.trimmed.insert(path.clone(), left);
            self.lose(node, Some("value"), path);
        }
        left == 0
    }

    /// The indices of the nodes that stay in the list at `slot`, where it changes.
    fn kept(&self, slot: &str) -> Option<HashSet<usize>> {
        self.steps(slot)
            .map(|steps| steps.iter().filter_map(|step| step.parse().ok()).collect())
    }

    fn lose(&mut self, node: V<'_>, field: Option<&str>, path: String) {
        let range = span(node).map(|(start_offset, end_offset)| ByteRange {
            start_offset,
            end_offset,
        });
        let node = ty(node);
        self.losses.push(match field {
            None => loss_entry(
                "structure-unspellable",
                format!("Carve source cannot spell a {node} node here"),
                path,
                range,
            ),
            Some(field) => loss_entry(
                "field-unspellable",
                format!("Carve source cannot spell field {field} of a {node} node here"),
                format!("{path}/{field}"),
                range,
            ),
        });
    }

    /// Whether the extension at `path` leaves its source.
    pub(super) fn drops_source(&self, path: &str) -> bool {
        self.refused.contains(path)
    }

    /// Makes the supplied tree `doc` the copy.
    pub(super) fn strip_json(&self, doc: &mut Value) {
        for path in &self.refused {
            if let Some(node) = doc.pointer_mut(path).and_then(|node| node.as_object_mut()) {
                node.remove("source");
            }
        }
        for (path, len) in &self.trimmed {
            if let Some(value) = doc.pointer_mut(&format!("{path}/value")) {
                let left = value.as_str().and_then(|text| text.get(..*len));
                *value = left.unwrap_or_default().into();
            }
        }
        // A list below another one is changed while its path still leads to it.
        let mut lists: Vec<_> = self.lists.iter().collect();
        lists.sort_by_key(|(path, _)| std::cmp::Reverse(path.len()));
        let mut moved = HashMap::new();
        for (path, steps) in lists {
            if let Some(nodes) = doc.pointer_mut(path).and_then(|list| list.as_array_mut()) {
                *nodes = self.changed(std::mem::take(nodes), path, steps, &mut moved);
            }
        }
    }

    /// The nodes that the list at `path` holds in the copy. The comments that leave it for a list above go to `moved`.
    pub(super) fn changed<T, L: IntoIterator<Item = T>, C: FromIterator<T>>(
        &self,
        nodes: L,
        path: &str,
        steps: &[String],
        moved: &mut HashMap<String, T>,
    ) -> C {
        let mut supplied: HashMap<String, T> = (nodes.into_iter().enumerate())
            .map(|(at, node)| (at.to_string(), node))
            .collect();
        let kept = (steps.iter())
            .filter_map(|step| {
                (supplied.remove(step)).or_else(|| moved.remove(&format!("{path}/{step}")))
            })
            .collect();
        for (at, node) in supplied {
            let path = format!("{path}/{at}");
            if self.moved.contains(&path) {
                moved.insert(path, node);
            }
        }
        kept
    }

    /// The nodes of the changed list at `path`, by their steps.
    pub(super) fn steps(&self, path: &str) -> Option<&[String]> {
        self.lists.get(path).map(Vec::as_slice)
    }

    /// The length that is left of the text at `path`, where it is trimmed.
    pub(super) fn trimmed_len(&self, path: &str) -> Option<usize> {
        self.trimmed.get(path).copied()
    }

    /// The path in the supplied tree of a path in the copy.
    fn supplied_path(&self, path: &str) -> String {
        let mut supplied = String::with_capacity(path.len());
        for token in path.split('/').skip(1) {
            let step = self.lists.get(&supplied).and_then(|steps| {
                let at = token.parse::<usize>().ok()?;
                steps.get(at)
            });
            supplied.push('/');
            supplied.push_str(step.map_or(token, String::as_str));
        }
        supplied
    }

    /// The path in the copy of a path in the supplied tree, or `None` in a node that left its list.
    pub(crate) fn forward(&self, path: &str) -> Option<String> {
        let (mut supplied, mut written) = (String::new(), String::new());
        for token in path.split('/').skip(1) {
            let step = match self.lists.get(&supplied) {
                Some(steps) => steps.iter().position(|step| step == token)?.to_string(),
                None => token.to_string(),
            };
            supplied = format!("{supplied}/{token}");
            written = format!("{written}/{step}");
        }
        Some(written)
    }

    /// `settings` with the layout at the paths of the copy.
    pub(crate) fn moved_settings(&self, settings: &Settings) -> Settings {
        let moved = |layout: &Vec<facts::Entry>| moved_layout(layout, |path| self.forward(path));
        Settings {
            layout: settings.layout.as_ref().map(moved),
            ..settings.clone()
        }
    }

    /// The losses `entries` of the write of the copy, with those of the nodes and blanks that left the tree `doc`.
    fn with_losses(&self, doc: V<'_>, mut entries: Vec<Entry>) -> Vec<Entry> {
        for entry in &mut entries {
            if let Some(path) = &entry.path {
                entry.path = Some(self.supplied_path(path));
            }
        }
        let reported: HashSet<_> = (entries.iter())
            .filter(|entry| entry.code == "field-unspellable")
            .filter_map(|entry| entry.path.clone())
            .collect();
        let is_new = |entry: &&Entry| (entry.path.as_ref()).is_none_or(|p| !reported.contains(p));
        entries.extend(self.losses.iter().filter(is_new).cloned());
        in_document_order(doc, entries)
    }
}

/// How often one source of each list is refused. After that all that are left are refused at once.
const SOURCE_ROUNDS: usize = 8;

/// Writes the tree `doc` with `write`, which gets the comments that leave its line blocks. The fallback of a source that
/// does not read back may hold more of them, so the tree is then written again.
pub(crate) fn without_line_comments<S>(
    doc: V<'_>,
    mut write: impl FnMut(Option<&LineBlockComments>) -> (S, Vec<Entry>),
) -> (S, Vec<Entry>) {
    let mut comments = LineBlockComments::of(doc, HashSet::new());
    let (mut refused, mut round) = (HashSet::new(), 0);
    loop {
        let (source, mut entries) = write(comments.as_ref());
        if let Some(comments) = &comments {
            entries = comments.with_losses(doc, entries);
        }
        let written = comments;
        comments = loop {
            if !refuse_sources(doc, &entries, round < SOURCE_ROUNDS, &mut refused) {
                return (source, entries);
            }
            round += 1;
            let next = LineBlockComments::of(doc, refused.clone());
            if !same_changes(next.as_ref(), written.as_ref()) {
                break next;
            }
        };
    }
}

/// Whether the copies of `one` and `other` have the same lists and texts.
fn same_changes(one: Option<&LineBlockComments>, other: Option<&LineBlockComments>) -> bool {
    match (one, other) {
        (Some(one), Some(other)) => one.lists == other.lists && one.trimmed == other.trimmed,
        (one, other) => one.is_none() && other.is_none(),
    }
}

/// Adds the paths of the lost extensions in `doc` that have a source. One behind another may read back once the comments
/// of that one are gone, so with `first` only the first of each list is refused. Returns whether there is a new one.
fn refuse_sources(
    doc: V<'_>,
    entries: &[Entry],
    first: bool,
    refused: &mut HashSet<String>,
) -> bool {
    let before = refused.len();
    let mut lists = HashSet::new();
    let lost = entries.iter().filter(|e| e.code == "structure-unspellable");
    for path in lost.filter_map(|entry| entry.path.as_ref()) {
        let has_source = pointer(doc, path).is_some_and(|node| {
            let kind = kind(node);
            (kind == NodeKind::InlineExtension || kind == NodeKind::BlockExtension)
                && node.get("source").is_some()
        });
        let list = path.rsplit_once('/').map(|(list, _)| list);
        if has_source && !refused.contains(path) && (lists.insert(list) || !first) {
            refused.insert(path.clone());
        }
    }
    refused.len() > before
}
