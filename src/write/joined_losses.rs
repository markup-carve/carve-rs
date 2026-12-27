//! C2-W-117: the field losses of the supplied text pieces that one joined write
//! covers, read from the line context of the written bytes.

use super::boundaries::{Boundaries, Position, Start};
use super::node::{children, kind};
use super::{Coalesced, TEXT_AT, node, trim};
use crate::api::{DiagnosticCode, Entry, RecordCode};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use std::collections::{HashMap, HashSet};
use std::ops::Range;

/// The view used for emission, with paths from before C2-W-151 trimming.
pub(super) struct WrittenLines<'a, 't> {
    pub doc: V<'t>,
    pub trimmed: Option<&'a trim::PathMap>,
    pub edges: Boundaries,
    pub joined: &'a Coalesced,
}

/// The losses of a write by the path of their node or field.
struct Losses<'a> {
    fields: HashMap<&'a str, &'a Entry>,
    nodes: HashMap<&'a str, &'a Entry>,
}

impl<'a> Losses<'a> {
    fn new(losses: &'a [Entry]) -> Self {
        let of = |code| {
            losses
                .iter()
                .filter(|entry| entry.code == RecordCode::Known(code))
                .filter_map(|entry| {
                    let path = entry.path.as_deref()?;
                    Some((path.split_once(TEXT_AT).map_or(path, |(p, _)| p), entry))
                })
                .collect()
        };
        Self {
            fields: of(DiagnosticCode::FieldUnspellable),
            nodes: of(DiagnosticCode::StructureUnspellable),
        }
    }

    fn is_empty(&self) -> bool {
        self.fields.is_empty() && self.nodes.is_empty()
    }

    /// The loss of the value `field` of the text at `path`, of a run that lost its value. A run that is lost as a node is
    /// reported at its first text, so a CR that a later text loses is not.
    fn of_text(&self, joined: &Coalesced, path: &str, is_later_cr: bool) -> Option<Entry> {
        let field = format!("{path}/value");
        let mut entry = if let Some(loss) = self.fields.get(joined.forward(&field).as_str()) {
            (*loss).clone()
        } else {
            let lost = self.nodes.get(joined.forward(path).as_str());
            let mut entry = (*lost.filter(|_| is_later_cr)?).clone();
            entry.code = RecordCode::Known(DiagnosticCode::FieldUnspellable);
            entry.message = "Carve source cannot spell field value of a text node here".into();
            entry
        };
        entry.path = Some(field);
        Some(entry)
    }
}

/// C2-W-117: each original text value changed by a losing joined run keeps
/// its own field entry, even when the joined write emitted only one.
pub(super) fn joined_value_losses(
    doc: V<'_>,
    lines: &WrittenLines<'_, '_>,
    losses: &[Entry],
) -> Vec<Entry> {
    let losses = Losses::new(losses);
    if losses.is_empty() {
        return Vec::new();
    }
    let edges = lines.edges.mapped(lines.doc, doc, |path| {
        let trimmed = lines.trimmed.map(|paths| paths.remap(path));
        lines.joined.remap(trimmed.as_deref().unwrap_or(path))
    });
    let mut additional = Vec::new();
    let joined = lines.joined;
    for (parent, kept) in &joined.kept {
        let Some(nodes) = node::pointer(doc, parent).and_then(V::as_array) else {
            continue;
        };
        let form = break_form(doc, parent, &edges);
        let folded = form == BreakForm::JoinedCell;
        let (initial, nodes) = line_nodes(doc, parent, nodes, form);
        let mut position = initial;
        let blanks = std::cell::LazyCell::new(|| {
            let end = lines.pads_line_end(parent);
            let written = |run: Range<usize>| {
                let pieces = nodes.slice(run.start, run.end).unwrap_or_else(Arr::empty);
                let len = pieces.iter().map(|piece| node::text(piece).len()).sum();
                lines.run_end(&format!("{parent}/{}", run.start), len)
            };
            consumed_blanks(nodes, kept, &edges, (initial, end), folded, written)
        });
        for (index, piece) in nodes.iter().enumerate() {
            let before = position;
            position = edges.advance(piece, position, initial, folded);
            if kind(piece) != NodeKind::Text {
                continue;
            }
            let path = format!("{parent}/{index}");
            // The primary loss may point into a later piece, so the first
            // one also needs a check. append_new_losses deduplicates paths.
            let value = node::text(piece);
            let loses_cr = lines.loses_cr(&path, value, nodes.from(index + 1), form);
            let consumed = loses_cr
                || before.consumes(value)
                || (ends_in_blanks(piece) && blanks.contains(&index))
                || value.contains('\n');
            if consumed {
                additional.extend(losses.of_text(
                    joined,
                    &path,
                    loses_cr && joined.offsets.contains_key(&path),
                ));
            }
        }
    }
    additional
}

// A comment or exposed line end consumes preceding blanks across joined
// pieces. The writer already normalizes a direct soft break (C2-W-151).
fn consumed_blanks(
    nodes: Arr<'_>,
    kept: &[usize],
    edges: &Boundaries,
    (initial, line_end): (Position, bool),
    folded: bool,
    written: impl Fn(Range<usize>) -> RunEnd,
) -> HashSet<usize> {
    let mut blanks = HashSet::new();
    let mut consumed = line_end;
    let mut end = nodes.len();
    // What follows a run once the trim pass has dropped the blank texts behind it.
    let mut follower = end;
    // A physical line end crosses invisible siblings. Only the value
    // directly trimmed or containing the LF gets the exemption, so
    // restart it at each retained index from C2-A-040 coalescing.
    for &start in kept.iter().rev().filter(|&&i| i < nodes.len()) {
        // The writer trimmed the blanks of a run that ends its written line without a loss (C2-W-151).
        let run_end = written(start..end);
        let mut exempt = run_end == RunEnd::Trimmed
            || node::is(nodes.get(follower), NodeKind::SoftBreak)
            || (follower == nodes.len() && initial != Position::Interior);
        for index in (start..end).rev() {
            let Some(n) = nodes.get(index) else { continue };
            let start = edges.start_at(n, initial, folded);
            if consumed && !exempt && ends_in_blanks(n) {
                blanks.insert(index);
            }
            match start {
                Start::Empty | Start::Blanks => {}
                Start::Comment => {
                    consumed = true;
                    exempt = false;
                }
                Start::LineFeed | Start::PaddedLineFeed => {
                    consumed = !folded;
                    exempt = kind(n) == NodeKind::Text;
                }
                Start::Other => consumed = false,
            }
        }
        end = start;
        if run_end != RunEnd::Dropped {
            follower = start;
        }
    }
    blanks
}

/// What is left of a joined text after the trim pass.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RunEnd {
    Kept,
    Trimmed,
    Dropped,
}

fn ends_in_blanks(node: V<'_>) -> bool {
    kind(node) == NodeKind::Text
        && !super::inline::text_suffix(node)
        && node::text(node).ends_with([' ', '\t'])
}

fn line_nodes<'a>(
    doc: V<'_>,
    parent: &str,
    nodes: Arr<'a>,
    form: BreakForm,
) -> (Position, Arr<'a>) {
    let owner = parent
        .strip_suffix("/children")
        .and_then(|path| node::pointer(doc, path));
    let inline = if owner.is_some_and(|n| kind(n) == NodeKind::Line) {
        node::line_inlines(nodes)
    } else {
        nodes
    };
    let position = if form == BreakForm::LineBlock {
        Position::LineBlock
    } else if owner.is_some_and(holds_line) {
        Position::Leading
    } else {
        Position::Interior
    };
    (position, inline)
}

fn line_children(owner: V<'_>) -> Arr<'_> {
    if kind(owner) == NodeKind::Line {
        node::line_inlines(children(owner))
    } else {
        children(owner)
    }
}

fn holds_line(owner: V<'_>) -> bool {
    matches!(
        kind(owner),
        NodeKind::Paragraph
            | NodeKind::Heading
            | NodeKind::DefinitionTerm
            | NodeKind::CellParagraph
            | NodeKind::Line
            | NodeKind::CitationDefinition
    )
}

impl WrittenLines<'_, '_> {
    /// What the trim pass left of the joined text at `path`, whose pieces have `len` bytes (C2-W-151).
    fn run_end(&self, path: &str, len: usize) -> RunEnd {
        let Some(paths) = self.trimmed else {
            return RunEnd::Kept;
        };
        let Some(path) = paths.forward(&self.joined.forward(path)) else {
            return RunEnd::Dropped;
        };
        match node::pointer(self.doc, &path) {
            Some(text) if node::text(text).len() < len => RunEnd::Trimmed,
            _ => RunEnd::Kept,
        }
    }

    /// Whether padding written at the end of the list at `parent` ends a source line.
    fn pads_line_end(&self, parent: &str) -> bool {
        let joined = self.joined.forward(parent);
        let path = match self.trimmed {
            Some(paths) => paths.forward(&joined),
            None => Some(joined),
        };
        let owner = path
            .as_deref()
            .and_then(|path| path.strip_suffix("/children"))
            .and_then(|path| node::pointer(self.doc, path))
            .filter(|owner| holds_line(*owner));
        owner.is_some_and(|owner| {
            // write_content trims behind a final text itself; a cell keeps that padding.
            kind(owner) == NodeKind::CellParagraph
                || !node::is(line_children(owner).last(), NodeKind::Text)
        })
    }

    // A CR changes only when its next written byte is LF. Work in the
    // normalized view so an empty child joined to a trimmed blank is gone.
    fn loses_cr(&self, path: &str, value: &str, behind: Arr<'_>, form: BreakForm) -> bool {
        let end = value.trim_end_matches([' ', '\t']);
        if !end.ends_with('\r') || matches!(form, BreakForm::Cell | BreakForm::JoinedCell) {
            return false;
        }
        // Line-end trimming removes only the blanks between the CR and an LF. The texts of the supplied tree tell what
        // follows, as trimming moves the offsets in the written run.
        let texts = (behind.iter()).take_while(|node| kind(*node) == NodeKind::Text);
        let next = texts
            .flat_map(|node| node::text(node).bytes())
            .find(|byte| !matches!(byte, b' ' | b'\t'));
        if let Some(byte) = next {
            return byte == b'\n';
        }
        let joined = self.joined.forward(path);
        let path = match self.trimmed {
            Some(paths) => paths.forward(&joined),
            None => Some(joined),
        };
        let Some(path) = path else {
            return false;
        };
        node::pointer(self.doc, &path).is_some_and(|run| {
            let has_blanks = node::text(run).ends_with([' ', '\t']);
            after_child(self.doc, &path, form, &self.edges, has_blanks)
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BreakForm {
    LineBlock,
    Cell,
    JoinedCell,
    Bare,
    Escaped,
}

fn break_form(doc: V<'_>, parent: &str, edges: &Boundaries) -> BreakForm {
    let mut path = parent.strip_suffix("/children").unwrap_or(parent);
    while let Some(node) = node::pointer(doc, path) {
        match kind(node) {
            NodeKind::CellParagraph if edges.joined_cell(node) => return BreakForm::JoinedCell,
            NodeKind::CellParagraph => return BreakForm::Cell,
            NodeKind::Line => return BreakForm::LineBlock,
            NodeKind::Div if edges.has_hard_break_opener(node) => return BreakForm::Bare,
            _ => {}
        }
        let Some((parent, _)) = path.rsplit_once("/children/") else {
            break;
        };
        path = parent;
    }
    BreakForm::Escaped
}

fn followed_by_lf(
    doc: V<'_>,
    owner: &str,
    at: usize,
    form: BreakForm,
    edges: &Boundaries,
    mut blanks: bool,
) -> bool {
    let Some(parent) = node::pointer(doc, owner) else {
        return false;
    };
    let siblings = line_children(parent);
    blanks &= !trimmed_before_break(siblings.get(at.saturating_sub(1)), siblings.get(at));
    for (offset, next) in siblings.from(at).into_iter().enumerate() {
        let index = at + offset;
        if kind(next) == NodeKind::HardBreak {
            let terminal = index + 1 == siblings.len() && holds_line(parent);
            return !blanks && matches!(form, BreakForm::Bare | BreakForm::LineBlock) && !terminal;
        }
        match edges.start(next) {
            Start::Empty => continue,
            Start::Blanks => {}
            Start::LineFeed => return !blanks,
            Start::Other | Start::Comment | Start::PaddedLineFeed => return false,
        }
        // write_part_into trims only the one text directly before a soft break.
        if !trimmed_before_break(Some(next), siblings.get(index + 1)) {
            blanks = true;
        }
    }
    if kind(parent) == NodeKind::SmallCaps {
        return after_child(doc, owner, form, edges, blanks);
    }
    // write_content trims the full buffer only if the final node is text,
    // after line_inlines has detached lazy comments (C2-B-024, C2-W-151).
    holds_line(parent) && (!blanks || node::is(siblings.last(), NodeKind::Text))
}

fn trimmed_before_break(node: Option<V<'_>>, next: Option<V<'_>>) -> bool {
    node::is(node, NodeKind::Text) && node::is(next, NodeKind::SoftBreak)
}

fn after_child(doc: V<'_>, path: &str, form: BreakForm, edges: &Boundaries, blanks: bool) -> bool {
    let Some((parent, index)) = path.rsplit_once("/children/") else {
        return false;
    };
    index
        .parse::<usize>()
        .is_ok_and(|at| followed_by_lf(doc, parent, at + 1, form, edges, blanks))
}

pub(super) fn append_new_losses(losses: &mut Vec<Entry>, additional: Vec<Entry>) {
    if additional.is_empty() {
        return;
    }
    let mut seen: HashSet<String> = losses
        .iter()
        .filter(|entry| entry.code == RecordCode::Known(DiagnosticCode::FieldUnspellable))
        .filter_map(|entry| entry.path.clone())
        .collect();
    for entry in additional {
        if entry
            .path
            .as_ref()
            .is_some_and(|path| seen.insert(path.clone()))
        {
            losses.push(entry);
        }
    }
}
