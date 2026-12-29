//! C2-W-117: the writer copies the source of a citation, and its brackets can take in the label of a link beside it. A
//! backslash in front of that source keeps the link.

use super::code_runs::{JoinedCode, is_spelled_slot};
use super::copied_links::Origins;
use super::for_each_owned_node_mut;
use super::inline::holds_nothing;
use super::kept_links::{Coverage, LostLinks};
use super::node::{for_each_slot, has, kind, s, text};
use super::respelling::Respelling;
use super::stray_code::Written;
use crate::ast::NodeKind;
use crate::ast::owned::{Document, Node};
use crate::view::V;
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet, VecDeque};

/// How many citations of a run are tried, so that the cost stays linear in it.
const TRIES: usize = 8;
/// A round writes the whole tree at most twice, so the cost stays linear.
const ROUNDS: usize = 8;
const PROBE: &str = "probe";
const PROBE_LINK: &str = "[probe](probe)";
/// Stands in front of a run, so that no block opens there.
const IN_LINE: char = '\u{E000}';

/// The citations that take a backslash.
pub(super) struct EscapedCitations {
    paths: HashSet<String>,
}

impl EscapedCitations {
    /// Those of `doc` whose source can take in one of the links at `lost`, or be taken in by it. The nodes at
    /// `unspelled` are lost as a whole.
    fn of(doc: V<'_>, lost: &HashSet<String>, unspelled: &HashSet<&str>) -> Option<Self> {
        let mut finder = Finder {
            lost,
            unspelled,
            paths: HashSet::new(),
            run: Vec::new(),
            is_behind: false,
            depth: 0,
        };
        finder.enter_slots(doc, "");
        let paths = finder.paths;
        (!paths.is_empty()).then_some(Self { paths })
    }

    pub(super) fn paths(&self) -> impl Iterator<Item = &str> {
        self.paths.iter().map(String::as_str)
    }

    pub(super) fn put_in_document(&self, doc: &mut Document) {
        for_each_owned_node_mut(doc, &mut |node, path| {
            if let Node::CitationGroup(group) = node
                && self.paths.contains(path)
            {
                group.raw = format!("\\{}", group.raw).into();
            }
            false
        });
    }
}

/// A part of a run: a citation, or a plain text without a path.
struct Part<'t> {
    path: Option<String>,
    source: &'t str,
}

/// Finds the citations that take a link beside them.
struct Finder<'t, 'l> {
    lost: &'l HashSet<String>,
    unspelled: &'l HashSet<&'l str>,
    paths: HashSet<String>,
    /// The citations and plain texts right in front of the walk.
    run: Vec<Part<'t>>,
    /// Whether a lost shortcut stands right in front.
    is_behind: bool,
    /// How many nodes in brackets stand around the walk. An escaped opener in one would leave its own bracket to the
    /// closer of that one.
    depth: usize,
}

impl<'t> Finder<'t, '_> {
    fn enter_slots(&mut self, node: V<'t>, path: &str) {
        let is_lost = self.unspelled.contains(path);
        for_each_slot(node, true, &mut |nodes, step, single| {
            if !is_spelled_slot(node, step, is_lost) {
                return;
            }
            for (at, child) in nodes.iter().enumerate() {
                let path = if single {
                    format!("{path}/{step}")
                } else {
                    format!("{path}/{step}/{at}")
                };
                self.enter(child, path);
            }
        });
    }

    fn enter(&mut self, node: V<'t>, path: String) {
        match kind(node) {
            NodeKind::CitationGroup => return self.add_citation(node, path),
            NodeKind::Text if !self.run.is_empty() && is_plain(text(node)) => {
                let source = text(node);
                return self.run.push(Part { path: None, source });
            }
            NodeKind::Link if self.lost.contains(&path) && self.depth == 0 => {
                self.paths.extend(opener_of(&self.run));
            }
            _ => {}
        }
        let is_bare = is_bare(node, self.unspelled.contains(path.as_str()));
        if !is_bare {
            self.leave(false);
        }
        let brackets = usize::from(is_bracketed(node));
        self.depth += brackets;
        self.enter_slots(node, &path);
        self.depth -= brackets;
        if !is_bare {
            self.leave(is_shortcut(node) && self.lost.contains(&path));
        }
    }

    fn add_citation(&mut self, node: V<'t>, path: String) {
        let source = s(node, "raw").unwrap_or_default();
        // What makes a link, a reference or a span of the brackets in front of it.
        if self.is_behind && self.depth == 0 && source.starts_with(['[', '(', '{']) {
            self.paths.insert(path.clone());
        }
        self.is_behind = false;
        self.run.push(Part {
            path: Some(path),
            source,
        });
    }

    fn leave(&mut self, is_behind: bool) {
        self.run.clear();
        self.is_behind = is_behind;
    }
}

/// Whether a text is written as it is and can stand in a label or a target of a copied source, or close it.
fn is_plain(value: &str) -> bool {
    !value.is_empty() && (value.chars()).all(|c| c.is_alphanumeric() || " .,:;/)]-".contains(c))
}

/// Whether `node` writes its content alone, so that what stands beside it stands beside that content.
fn is_bare(node: V<'_>, is_lost: bool) -> bool {
    match kind(node) {
        NodeKind::Text => text(node).is_empty(),
        NodeKind::SmallCaps => true,
        NodeKind::InlineExtension => is_qualified(node) && (is_lost || !has(node, "source")),
        _ => holds_nothing(node),
    }
}

fn is_qualified(node: V<'_>) -> bool {
    s(node, "name").is_some_and(|name| name.contains('.'))
}

/// Whether `node` writes its content in brackets.
fn is_bracketed(node: V<'_>) -> bool {
    match kind(node) {
        NodeKind::Link | NodeKind::Span | NodeKind::InlineFootnote => true,
        NodeKind::InlineExtension => !is_qualified(node),
        _ => false,
    }
}

fn is_shortcut(node: V<'_>) -> bool {
    matches!(kind(node), NodeKind::Link | NodeKind::Image) && s(node, "refForm") == Some("shortcut")
}

/// The path of the last citation of `run` whose escaped bracket frees a link behind the run. The parser decides what is
/// a bracket.
fn opener_of(run: &[Part<'_>]) -> Option<String> {
    if !run.last()?.source.ends_with(']') {
        return None;
    }
    let openers = run.iter().enumerate().rev();
    let openers = openers.filter(|(_, part)| part.path.is_some() && part.source.starts_with('['));
    openers.take(TRIES).find_map(|(opener, part)| {
        let mut source = String::from(IN_LINE);
        for (at, part) in run.iter().enumerate() {
            if at == opener {
                source.push('\\');
            }
            source.push_str(part.source);
        }
        source.push_str(PROBE_LINK);
        ends_in_probe(&source).then(|| part.path.clone()).flatten()
    })
}

/// Whether `source` is a paragraph that ends in the probe as a link.
fn ends_in_probe(source: &str) -> bool {
    let arena = crate::Arena::for_input(source);
    let options = crate::RenderOptions::default();
    let read = crate::prepare(source, &options, &arena, &mut Vec::new());
    read.is_ok_and(|(doc, _, _)| match doc.children {
        [crate::ast::Node::Paragraph(paragraph), ..] => {
            let last = paragraph.children.last().map(V::Node);
            last.is_some_and(|last| kind(last) == NodeKind::Link && s(last, "href") == Some(PROBE))
        }
        _ => false,
    })
}

/// How many nodes of each kind a tree holds, but for those that a lost link changes by itself and those that only show
/// text.
#[derive(Default)]
struct Kinds<'t> {
    counts: HashMap<NodeKind, usize>,
    /// The sources of the citations.
    cited: HashSet<&'t str>,
}

impl<'t> Kinds<'t> {
    fn of(root: V<'t>, origins: &Origins) -> Self {
        let mut kinds = Self::default();
        kinds.enter(root, origins);
        kinds
    }

    fn enter(&mut self, node: V<'t>, origins: &Origins) {
        let kind = kind(node);
        if kind == NodeKind::CitationGroup {
            self.cited.extend(s(node, "raw"));
        }
        let is_counted = !matches!(
            kind,
            NodeKind::Text
                | NodeKind::Link
                | NodeKind::Image
                | NodeKind::Mention
                | NodeKind::SmartPunctuation
        );
        if is_counted && !origins.is_copied(node) {
            *self.counts.entry(kind).or_default() += 1;
        }
        for_each_slot(node, false, &mut |nodes, step, _| {
            if is_spelled_slot(node, step, false) {
                nodes.iter().for_each(|child| self.enter(child, origins));
            }
        });
    }

    /// How many of these `source`, a write of the tree `doc`, holds, by kind.
    fn kept_in(&self, doc: V<'_>, source: &str) -> HashMap<NodeKind, usize> {
        let arena = crate::Arena::for_input(source);
        let options = crate::RenderOptions::default();
        let Ok((read, _, _)) = crate::prepare(source, &options, &arena, &mut Vec::new()) else {
            return HashMap::new();
        };
        let origins = Origins::of(doc, &self.cited, source);
        let found = Kinds::of(V::Doc(arena.alloc(read)), &origins).counts;
        let counts = self.counts.iter();
        let kept = counts.map(|(kind, count)| {
            let found = found.get(kind).copied().unwrap_or_default();
            (*kind, found.min(*count))
        });
        kept.collect()
    }
}

/// A write of a tree with escaped citations.
struct Attempt {
    written: Written,
    lost: LostLinks,
    /// How many nodes of each kind of the tree it keeps.
    kept: HashMap<NodeKind, usize>,
}

/// Finds the citations of `doc` whose copied brackets take in a link beside them.
pub(super) struct FreedLinks<'a, 't, F> {
    doc: V<'t>,
    code: &'a JoinedCode,
    again: &'a F,
    kinds: OnceCell<Kinds<'t>>,
}

impl<'a, 't, F: Fn(&Respelling<'_>) -> Option<Written>> FreedLinks<'a, 't, F> {
    /// `again` writes `doc` with the joined code spans `code` and escaped citations.
    pub(super) fn new(doc: V<'t>, code: &'a JoinedCode, again: &'a F) -> Self {
        Self {
            doc,
            code,
            again,
            kinds: OnceCell::new(),
        }
    }

    /// How many nodes of each kind `source` keeps.
    fn kept_in(&self, source: &str) -> HashMap<NodeKind, usize> {
        let kinds = || Kinds::of(self.doc, &Origins::default());
        self.kinds.get_or_init(kinds).kept_in(self.doc, source)
    }

    /// The write with a backslash at `citations`. `first` is the one without any.
    fn attempt(&self, first: &Written, citations: &EscapedCitations) -> Option<Attempt> {
        let written = (self.again)(&Respelling {
            citations: Some(citations),
            code: self.code,
        })?;
        let written = self.code.with_losses(self.doc, first, written)?;
        Some(Attempt {
            lost: LostLinks::of(self.doc, &written),
            kept: self.kept_in(&written.0),
            written,
        })
    }

    /// The best write and what it lacks, where `first` lacks `lost`. Where some citations cannot take the backslash, the
    /// others are found by halves.
    pub(super) fn find(&self, first: Written, lost: LostLinks) -> (Written, LostLinks) {
        let mut all: Vec<String> = lost.paths.iter().cloned().collect();
        all.sort_unstable();
        let mut parts = VecDeque::from([all]);
        let mut freed: Vec<String> = Vec::new();
        let mut best: Option<Attempt> = None;
        let first_kept = OnceCell::new();
        let is_better = |attempt: &Attempt, best: Option<&Attempt>, limit: usize| {
            let kept = best.map_or_else(
                || first_kept.get_or_init(|| self.kept_in(&first.0)),
                |best| &best.kept,
            );
            let keeps = |(kind, count): (&NodeKind, &usize)| {
                attempt.kept.get(kind).copied().unwrap_or_default() >= *count
            };
            // A freed link is not paid for with another one.
            attempt.lost.paths.len() <= limit
                && attempt.lost.paths.is_subset(&lost.paths)
                && kept.iter().all(keeps)
        };
        let unspelled = Coverage::of(self.doc, &first.1).lost;
        let citations_at =
            |paths: &HashSet<String>| EscapedCitations::of(self.doc, paths, &unspelled);
        for _ in 0..ROUNDS {
            let Some(part) = parts.pop_front() else {
                break;
            };
            let paths: HashSet<_> = freed.iter().chain(&part).cloned().collect();
            // Where no citation takes one of these links, none takes one of a half of them.
            let Some(citations) = citations_at(&paths) else {
                continue;
            };
            let left = best.as_ref().map_or(&lost, |best| &best.lost).paths.len();
            let attempt = self.attempt(&first, &citations);
            let attempt =
                attempt.filter(|attempt| is_better(attempt, best.as_ref(), left.saturating_sub(1)));
            let Some(attempt) = attempt else {
                if part.len() > 1 {
                    let (one, other) = part.split_at(part.len() / 2);
                    parts.extend([one.to_vec(), other.to_vec()]);
                }
                continue;
            };
            let (gone, kept): (Vec<_>, Vec<_>) =
                (paths.into_iter()).partition(|path| attempt.lost.paths.contains(path));
            freed = kept;
            let left = attempt.lost.paths.len();
            best = Some(attempt);
            // A backslash that freed no link goes again.
            if !gone.is_empty()
                && let Some(citations) = citations_at(&freed.iter().cloned().collect())
                && let Some(fewer) = self.attempt(&first, &citations)
                && is_better(&fewer, best.as_ref(), left)
            {
                best = Some(fewer);
            }
        }
        best.map_or((first, lost), |best| (best.written, best.lost))
    }
}
