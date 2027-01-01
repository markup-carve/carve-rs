//! The escaping test of the writer (C2-W-088 to C2-W-091): the written blocks
//! are parsed again and compared with the tree they were written from. Where
//! the parse reads a construct that the tree does not hold, the opener of that
//! construct takes a backslash; where a construct of the tree did not form, it
//! takes its other spelling (C2-W-005). What neither repairs is a loss.

use super::inline::write_inlines;
use super::node::{
    Fields, N, children, has, id, is_break, pos_field, result_fields, s, skipped_in, text, title,
};
use super::state::Writer;
use crate::ast::NodeKind;
use crate::hash::{AddrMap, AddrSet};
use crate::view::{Arr, V};
use crate::write::grammar::{self, ch};
use crate::write::node::kind;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

mod across;
mod blank_paragraphs;
mod brackets;
mod broken_lines;
mod caret_label;
mod cell_spaces;
mod closer_chain;
mod compare;
mod escape;
mod line_ends;
mod list_key;
mod literal;
mod match_chars;
mod match_nodes;
mod note_scan;
mod opened_line;
mod opener_shape;
mod pending_note;
mod placed_lines;
mod probe;
mod probe_chain;
mod read_blocks;
mod respell;
mod resume;
mod resync;
mod sign_runs;
mod split_text;
#[path = "check_stage_b.rs"]
mod stage_b_table;
mod unheld;
pub use across::{Partners, escape_partner_closers, partner_closers};
use across::{
    escape_across_closer, escape_content_construct, escape_content_line, escape_opener,
    opener_shift, run_offset,
};
#[cfg(test)]
pub use brackets::holds_caret_link;
pub use brackets::{drop_dependent_trials, drop_early_trials, extend_chains};
pub use caret_label::forms_in_pending_note;
use caret_label::holds_caret_pair;
pub(in crate::write) use cell_spaces::{holds_lost_hard_break, holds_unreadable_break};
pub(in crate::write) use closer_chain::later_closers;
pub use compare::has_no_spelling;
pub(super) use compare::with_lost_content;
use compare::{compare_block, compare_inline, compare_written, missing_block};
pub use escape::escape_at;
use escape::{
    CONTENT_OPENER_STEP, RESPELL_STEPS, ends_line_with_cr, escape_after, escape_attribute_key,
    escape_before, escape_before_extension, escape_closer_before_brace, escape_end,
    escape_in_content, escape_line_start, escape_owner_mark, has_other_form, is_escaped,
    joins_next, lose_value, opener_offsets, past_blanks, respell_step, text_at,
};
pub(super) use escape::{closing_mark, last_text, line_end_text, terminal_cr_loss};
use list_key::{ListKey, list_key};
use match_chars::{
    Cursor, InlineContext, after_text_node, construct_start, ended_early, escape_closer,
    escape_mark, is_blank, match_characters, parse_ends_in_text, reads_into_closer, repairs_inside,
};
use match_nodes::{holds_spelling, match_node, match_text, pass_unformed, reads_on};
use note_scan::escape_text_note;
pub use opened_line::place_opened_line_escapes;
use opener_shape::has_opener_shape;
use pending_note::every_caret_counts;
pub use pending_note::seed_text_note_closers;
use probe::{Site, Takes, probe_escapes};
pub use probe_chain::count_open_above;
use probe_chain::{Bracket, ProbeChains, ProbeKinds, advance_probe_chain, oust, probe_round};
pub(super) use respell::lone_brackets;
use respell::{
    content_flags, escape_content_opener, escape_key_caret, escape_lone_bracket, has_lone_bracket,
    respell, scan_lone_brackets, texts_below, written_texts_below,
};
use resync::{
    compare_inlines, drop_lost_content, repair_comment_closer, resync, resync_next_line,
    resync_repeated_line, set_anchor, step_over_lost_text, written_newlines,
};
use split_text::is_unrepairable;
pub use unheld::{compare_blocks, escape_openers};
use unheld::{escape_nested_openers, escape_run_opener, escape_run_opener_at, report_unheld};

fn refs(nodes: Arr<'_>) -> Vec<V<'_>> {
    nodes.iter().collect()
}

/// Written text for the read-back check and the arena its parse lives in: the
/// tree is read through a view and dropped with the arena, never built as JSON.
pub struct Chunk {
    text: String,
    arena: crate::Arena,
    /// C2-I-118: the constructs open around the written content where it stands.
    open_above: usize,
}

impl Chunk {
    pub fn new(text: String) -> Self {
        Self::nested(text, 0)
    }

    /// Content written apart from the `open_above` constructs around it, read as nesting no deeper than in place.
    pub fn nested(text: String, open_above: usize) -> Self {
        let arena = crate::Arena::for_input(&text);
        Self {
            text,
            arena,
            open_above,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The tree with the definitions of the document `w` writes.
    pub fn parse<'c>(&'c self, w: &mut Writer<'_>) -> V<'c> {
        let keys = std::sync::Arc::clone(&w.link_keys);
        self.parse_keys(w, Some(&keys))
    }

    /// The pre-resolve tree with the link keys `keys` and the abbreviations of
    /// the document in scope. Each call counts toward the repair limit.
    pub fn parse_keys<'c>(&'c self, w: &mut Writer<'_>, keys: Option<&HashSet<String>>) -> V<'c> {
        w.parses += 1;
        w.work_chars = w.work_chars.saturating_add(self.text.len());
        self.read(w, keys)
    }

    /// The tree as [`Self::parse_keys`] reads it, counted toward no limit.
    pub fn read<'c>(&'c self, w: &Writer<'_>, keys: Option<&HashSet<String>>) -> V<'c> {
        #[cfg(test)]
        super::READ_CHARS.with(|count| count.set(count.get() + self.text.len()));
        let source = crate::source::Source::new(&self.text);
        let out = crate::block::scan(&source);
        let links = keys.map_or(
            crate::tree::LinkScope::Layered(&[]),
            crate::tree::LinkScope::Fixed,
        );
        let (doc, _) = crate::tree::build_nested(
            &source,
            &self.arena,
            out.events,
            (links, &w.abbreviations),
            self.open_above,
        );
        if w.extensions.is_empty() {
            return V::Doc(self.arena.alloc(doc));
        }
        let mut v = serde_json::to_value(&doc).unwrap_or_default();
        if let Some(m) = v.as_object_mut() {
            m.insert("type".into(), "document".into());
        }
        super::extension::apply_claims(&mut v, &w.extensions, &self.text, &w.scope());
        V::Json(self.arena.json(v))
    }

    /// The tree of the whole written document, for the check of C2-W-144; it is
    /// no repair parse of a group, so it counts toward no limit.
    pub fn read_written<'c>(&'c self, w: &Writer<'_>) -> V<'c> {
        self.read(w, Some(&w.link_keys))
    }
}

/// C2-W-133: whether the repairs of the document have parsed more than its budget.
pub fn exhausted(w: &Writer<'_>) -> bool {
    w.work_chars > w.work_limit || w.work_chars > w.work_cap
}

/// What a construct of the parse was, as far as the chains of one round read it.
#[derive(Debug, Clone)]
pub struct Built {
    kind: NodeKind,
    start: Option<usize>,
    holds_closer: bool,
}

/// One comparison of written blocks with their parse: what it asks the next write to change.
#[derive(Default)]
pub struct Check<'t> {
    /// The group comparison uses the ordered Stage B repair procedure.
    pub procedure: RepairProcedure,
    pub(super) inline_context: InlineContext,
    /// The non-text nodes of the parse under comparison by the lines they span, or None without positions.
    pub(super) parsed_lines: Option<Vec<ParsedSpan>>,
    /// The line each node of the inline list under repair starts on, by the list's address, length and first node.
    pub(super) node_lines: Option<(ListKey, Vec<usize>)>,
    pub(super) attribute_text: stage_b_table::AttributeText,
    pub(super) line_brace: Option<stage_b_table::LineSearch>,
    /// Structural alignment of an inline run in this readback round, keyed by owner and parsed list.
    pub(super) inline_structure: HashMap<(usize, usize, usize, usize, usize), bool>,
    pub(super) node_structure: match_nodes::NodeStructure,
    /// C2-W-088: the escapes a line that opened a block asks for, placed after the round's line openers.
    pub(super) opened_lines: Vec<opened_line::OpenedEscape<'t>>,
    pub escapes: Vec<(N<'t>, usize)>,
    /// The entries of `escapes` by node, kept with it by `add_escape` and `drop_escape`.
    pub(super) escaped: AddrMap<usize, usize>,
    pub retracted: Vec<(N<'t>, usize)>,
    /// Repairs behind a node that its own earlier repair may close in place.
    pub behind: HashMap<(usize, usize), N<'t>>,
    /// A trailing text repair before a tree node; a construct in that text can replace it.
    pub before_node: Vec<(N<'t>, usize)>,
    /// C2-W-125: escapes an earlier case placed in the text a brace of case one now repairs; they come
    /// out when the text reads back without them.
    pub ousted: Vec<(N<'t>, usize)>,
    pub trials: Vec<(N<'t>, usize)>,
    /// Stage B trials of a node no C2-W-125 row repaired; carve-js asks no trial round there (carve-rs#5596).
    pub rowless_trials: HashSet<(usize, usize)>,
    /// The escapes behind signs of smart punctuation that the text joins.
    pub(super) sign_escapes: HashSet<(usize, usize)>,
    pub marks: AddrMap<usize, AddrMap<usize, bool>>,
    pub forms: Vec<N<'t>>,
    pub respelled: AddrSet<usize>,
    pub misaligned: bool,
    /// How many blocks of the group lost a field before this comparison, which does not name that loss again.
    pub known_losses: usize,
    /// C2-B-067, C2-W-124: how many lost lists and split blocks are read back as other blocks, so that the texts alone
    /// tell what to repair.
    pub text_only: usize,
    /// C2-W-088: the first byte of the nodes under comparison where these are the lines of a list that no term opens,
    /// found by their text (`placed_lines`). None elsewhere.
    pub(super) places: Option<AddrMap<usize, usize>>,
    pub losses: Vec<(N<'t>, Option<String>)>,
    /// C2-W-016: the last text of the group, whose CR `terminal_cr_loss` takes.
    pub(super) group_end: Option<usize>,
    /// C2-W-088: like `Sources::unread`, for this comparison. These are lost in every spelling and end no comparison.
    pub(super) unread: Vec<(N<'t>, Option<usize>)>,
    /// For a text in `losses`: the offset in its value of the first character that does not read back.
    pub value_at: AddrMap<usize, usize>,
    pub flags: u32,
    pub span_marks: bool,
    pub identity_v1: Option<()>,
    pub owner: Option<N<'t>>,
    /// Where the lines of the blocks under comparison stand.
    pub(super) body: Body,
    pub chains: Vec<(N<'t>, usize, Built)>,
    /// The written group. Each block takes it, so it is shared.
    pub source: Option<std::rc::Rc<str>>,
    /// C2-W-088: the escapes that make a line opener text, by node and offset.
    pub line_escapes: HashSet<(usize, usize)>,
    /// C2-W-088: the escapes of lines behind a row or a heading. The bare parse starts a block there, so they report
    /// their line kind although a trial placed them. The other openers of that kind join them.
    pub line_kinds: HashSet<(usize, usize)>,
    /// Escapes of a closer that ended a node early (C2-W-125 case five): a
    /// probe round gives them no kind (C2-W-088, CC-1568).
    pub closers: HashSet<(usize, usize)>,
    /// C2-W-088: where a text whose closer ended its node early starts in `source`, and the flags it was written
    /// with, by node.
    pub text_starts: AddrMap<usize, (usize, u32)>,
    /// An apparent construct that reads on from a tree node's own opener.
    pub read_on: HashSet<(usize, usize)>,
    /// C2-W-088: the escapes of block openers behind the marker of another block on the same line, which give no kind.
    pub own_escapes: HashSet<(usize, usize)>,
    /// C2-W-088: line-start braces the parse holds as text; their escapes give no kind.
    pub text_braces: HashSet<(usize, usize)>,
    /// The text whose start the parse read as a task box (`escape_task_box`).
    pub boxed: Option<usize>,
    /// C2-W-125: a closer inside the content under comparison took a backslash because it ended the content early.
    pub cut: bool,
    /// C2-W-088: a repeated round asks again behind a cut where the parse realigns (carve#7899).
    pub round: RoundKind,
    /// C2-W-088: the lone `[` of bracketed content that reported its kind; the repairs beside it stay in the candidate.
    pub lone_kinds: HashSet<(usize, usize)>,
    /// C2-W-125 case eight: the text `^[` kept bare in this round while their early closers took the backslash.
    pub early_closers: usize,
    /// C2-W-125 case eight: the text `^[` whose early closer this round already escaped, by node and offset.
    pub notes_done: HashSet<(usize, usize)>,
    /// The last caret pair of the list searched last, by address, length and first node of the list.
    pub(super) last_caret_pair: Option<(ListKey, Option<usize>)>,
    /// C2-W-088: the escapes of the openers of constructs the parse holds and the tree does not.
    pub constructs: Vec<(N<'t>, usize)>,
    /// The tree node where a list comparison first stopped at a difference it could not resync: the constructs
    /// behind it are reported (C2-W-088).
    pub stop_node: Option<N<'t>>,
    /// The openers `report_unheld` reported, by node and offset.
    pub unheld: Vec<(N<'t>, usize)>,
    /// Escapes C2-W-125 rows one and five place in the bare round (carve#7900): a construct reported there keeps
    /// its kind (C2-W-088).
    pub bare_rows: HashSet<(usize, usize)>,
    /// The note openers seen in the inline list under comparison.
    pub(super) note_scan: Option<Box<note_scan::NoteScan>>,
    /// Each byte whose backslash a repair took out again, by node, in the order of the repairs.
    pub(super) bared: Vec<(usize, usize)>,
    /// The run of smart punctuation read last.
    pub(super) sign_run: Option<sign_runs::SignRun>,
    /// The last text of a list that holds a `]`, with the backing slice and first node of the list.
    pub(super) last_bracket: Option<(ListKey, Option<usize>)>,
}

/// Where the lines of a container stand.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Body {
    #[default]
    AtMargin,
    /// At a content column, where a list marker interrupts a paragraph.
    AtContentColumn,
}

impl Body {
    /// Inside `container`. A block that sets no column of its own keeps that of the container around it.
    pub(super) const fn inside(self, container: NodeKind) -> Self {
        match container {
            NodeKind::ListItem | NodeKind::Footnote | NodeKind::DefinitionDescription => {
                Self::AtContentColumn
            }
            NodeKind::BlockQuote
            | NodeKind::Div
            | NodeKind::Admonition
            | NodeKind::Directive
            | NodeKind::BlockExtension => Self::AtMargin,
            _ => self,
        }
    }
}

/// What the parse of the inlines under comparison holds.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum ParsedInlines {
    TextOnly,
    TextAndBreaks,
    #[default]
    Other,
}

impl ParsedInlines {
    pub(super) fn of(nodes: Arr<'_>, spans: Option<&[ParsedSpan]>) -> Self {
        if let Some(spans) = spans {
            return match spans {
                [] => Self::TextOnly,
                _ if spans.iter().all(|span| span.is_break) => Self::TextAndBreaks,
                _ => Self::Other,
            };
        }
        if nodes.iter().all(|node| kind(node) == NodeKind::Text) {
            Self::TextOnly
        } else if nodes
            .iter()
            .all(|node| kind(node) == NodeKind::Text || is_break(Some(node)))
        {
            Self::TextAndBreaks
        } else {
            Self::Other
        }
    }

    pub(super) fn text_only(self) -> bool {
        self == Self::TextOnly
    }

    pub(super) fn text_or_breaks(self) -> bool {
        self != Self::Other
    }
}

/// A non-text node of a parsed inline list: its first and last line, counted from the list's first line.
#[derive(Clone, Copy)]
pub(super) struct ParsedSpan {
    start: i64,
    end: i64,
    is_break: bool,
}

impl ParsedSpan {
    fn lines(node: V<'_>) -> Option<(i64, i64)> {
        if let V::Node(n) = node {
            let pos = n.pos()?;
            return Some((i64::from(pos.start_line), i64::from(pos.end_line)));
        }
        Some((pos_field(node, "startLine")?, pos_field(node, "endLine")?))
    }

    /// The spans of the non-text nodes of `nodes`, or None where one has no position.
    pub(super) fn of(nodes: Arr<'_>) -> Option<Vec<Self>> {
        let first = nodes.get(0)?;
        let base = match first {
            V::Node(n) => i64::from(n.pos()?.start_line),
            _ => pos_field(first, "startLine")?,
        };
        let mut spans = Vec::new();
        for n in nodes.iter().filter(|n| kind(*n) != NodeKind::Text) {
            let (start, end) = Self::lines(n)?;
            spans.push(Self {
                start: start - base,
                end: end - base,
                is_break: is_break(Some(n)),
            });
        }
        Some(spans)
    }

    /// What the parse holds on the lines `start..=end`. The spans are those of siblings, so they stand in line order.
    pub(super) fn on_lines(spans: &[Self], start: i64, end: i64) -> ParsedInlines {
        let from = spans.partition_point(|s| s.end < start);
        let held = spans.iter().skip(from).take_while(|s| s.start <= end);
        let mut breaks = false;
        for span in held {
            if !span.is_break {
                return ParsedInlines::Other;
            }
            breaks = true;
        }
        if breaks {
            ParsedInlines::TextAndBreaks
        } else {
            ParsedInlines::TextOnly
        }
    }
}

/// Which comparison a check makes: an ordinary round, or one of the rounds that each add
/// what the parse before asked for.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum RoundKind {
    #[default]
    Ordinary,
    Repeated,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum RepairProcedure {
    #[default]
    Legacy,
    StageB,
}

impl<'t> Check<'t> {
    pub fn changes(&self) -> usize {
        self.escapes.len() + self.forms.len() + self.retracted.len()
    }

    /// C2-W-117: whether the comparison ran to its end and differs only at losses the write itself reported.
    pub(super) fn misses_only_reported(&self, w: &Writer<'_>) -> bool {
        self.stop_node.is_none()
            && self.unread.is_empty()
            && self.asks_no_change()
            && (self.losses.iter())
                .all(|(node, field)| w.sp.lost.contains_place(id(*node), field.as_deref()))
    }

    /// Whether the comparison ran to its end and asks for no other spelling, so its losses are those of the source.
    pub(super) fn is_settled(&self) -> bool {
        self.stop_node.is_none() && self.asks_no_change()
    }

    /// Whether the comparison found no difference.
    pub(super) fn asks_nothing(&self) -> bool {
        self.asks_no_change() && self.losses.is_empty()
    }

    fn asks_no_change(&self) -> bool {
        self.changes() == 0
            && !self.misaligned
            && self.trials.is_empty()
            && self.constructs.is_empty()
            && self.opened_lines.is_empty()
    }

    /// A Stage B check whose escapes are `escapes`, each once, as the reported openers of a kind pass.
    pub(super) fn seeded(escapes: &[(N<'t>, usize)]) -> Self {
        let mut check = Self {
            procedure: RepairProcedure::StageB,
            ..Self::default()
        };
        let mut seen = std::collections::HashSet::new();
        for &(node, at) in escapes {
            if seen.insert((id(node), at)) {
                check.add_escape(node, at);
            }
        }
        check
    }

    fn add_escape(&mut self, node: N<'t>, at: usize) {
        self.escapes.push((node, at));
        *self.escaped.entry(id(node)).or_default() += 1;
    }

    /// Takes the first escape of `escapes` at byte `at` of the node `node` out; false where there is none.
    pub fn drop_escape(&mut self, node: usize, at: usize) -> bool {
        let Some(p) = self
            .escapes
            .iter()
            .position(|&(n, a)| id(n) == node && a == at)
        else {
            return false;
        };
        self.escapes.remove(p);
        self.removed_escape(node);
        true
    }

    fn removed_escape(&mut self, node: usize) {
        if let Some(count) = self.escaped.get_mut(&node) {
            *count -= 1;
            if *count == 0 {
                self.escaped.remove(&node);
            }
        }
    }

    /// Takes every escape of `escapes` at byte `at` of the node `node` out.
    pub fn drop_escapes(&mut self, node: usize, at: usize) {
        while self.drop_escape(node, at) {}
    }

    /// Take every escape `take` is true for out in one pass and return them. Their marks stay.
    pub(super) fn take_escapes_if(
        &mut self,
        take: impl FnMut(N<'t>, usize) -> bool,
    ) -> Vec<(N<'t>, usize)> {
        self.take_escapes_from(0, take)
    }

    /// `take_escapes_if` among the escapes from `from` on.
    pub(super) fn take_escapes_from(
        &mut self,
        from: usize,
        mut take: impl FnMut(N<'t>, usize) -> bool,
    ) -> Vec<(N<'t>, usize)> {
        let from = from.min(self.escapes.len());
        let taken: Vec<_> = self
            .escapes
            .extract_if(from.., |(node, at)| take(*node, *at))
            .collect();
        for (node, _) in &taken {
            self.removed_escape(id(*node));
        }
        taken
    }

    /// Drop every escape `drop` is true for with its mark, in one pass, and return them.
    pub(super) fn drop_escapes_if(
        &mut self,
        drop: impl FnMut(N<'t>, usize) -> bool,
    ) -> Vec<(N<'t>, usize)> {
        let dropped = self.take_escapes_if(drop);
        for &(node, at) in &dropped {
            self.unmark(node, at);
        }
        dropped
    }

    /// Without its mark a later repair sees the character as bare again.
    fn unmark(&mut self, node: N<'t>, at: usize) {
        if let Some(marks) = self.marks.get_mut(&id(node)) {
            marks.remove(&at);
            self.bared.push((id(node), at));
        }
    }

    /// Repair a name that consumes following text before an earlier literal brace.
    fn repair_name_tail(&mut self, w: &Writer<'t>, es: &[N<'t>], i: usize) -> bool {
        let Some(node) = es.get(i).copied() else {
            return false;
        };
        matches!(kind(node), NodeKind::Tag | NodeKind::Mention)
            && text_at(es, i + 1).is_some_and(|next| reads_on(node, next))
            && escape_after(w, self, es, i)
    }

    fn preflight_respell(&mut self, w: &Writer<'t>, es: &[N<'t>], i: usize) -> Option<bool> {
        let node = es.get(i).copied()?;
        if is_unrepairable(w, node) {
            return Some(false);
        }
        // A preceding literal brace is the first Stage B table repair. Its
        // candidate must be tried before a named node's trailing text.
        if self.procedure == RepairProcedure::StageB
            && i.checked_sub(1)
                .and_then(|before| es.get(before))
                .and_then(|before| last_text(Some(*before)))
                .is_some_and(|before| text(before).ends_with(grammar::INCLUDE_OPEN))
        {
            return None;
        }
        self.repair_name_tail(w, es, i).then_some(true)
    }

    fn repair_note_or_tail(&mut self, w: &Writer<'t>, es: &[N<'t>], i: usize) -> bool {
        let Some(node) = es.get(i).copied() else {
            return false;
        };
        // A named inline host does not lengthen through punctuation after its closer.
        if self.procedure == RepairProcedure::StageB && has(node, "name") && has(node, "children") {
            return false;
        }
        let next = text_at(es, i + 1).map_or("", text);
        if next.starts_with(ch::RBRACKET) && escape_text_note(w, self, es.get(..i).unwrap_or(&[])) {
            return true;
        }
        // Behind the label of a reference only an attribute block still belongs to it. A `]` can close an
        // earlier note opener, so that text keeps the repair.
        let closed = kind(node) == NodeKind::Link
            && matches!(s(node, "refForm"), Some("collapsed" | "full"));
        kind(node) != NodeKind::Span
            && (!closed || next.starts_with(ch::LBRACE) || self.bracket_behind(es, i))
            && escape_after(w, self, es, i)
    }

    /// Whether a text behind `es[i]` holds a `]`. Each reference of a list asks, so the last such text is kept.
    fn bracket_behind(&mut self, es: &[N<'t>], i: usize) -> bool {
        let list = list_key(es);
        let last = match self.last_bracket {
            Some((known, last)) if known == list => last,
            _ => es
                .iter()
                .rposition(|n| kind(*n) == NodeKind::Text && text(*n).contains(ch::RBRACKET)),
        };
        self.last_bracket = Some((list, last));
        last.is_some_and(|last| last > i)
    }

    /// Whether `escapes` holds an escape in the node `node`.
    fn escapes_in(&self, node: usize) -> bool {
        self.escaped.contains_key(&node)
    }
}

fn same_value(a: V<'_>, b: Option<V<'_>>) -> bool {
    let Some(b) = b else { return false };
    match (a.as_array(), b.as_array()) {
        (Some(x), Some(y)) => {
            return x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same_value(p, Some(q)));
        }
        (None, None) => {}
        _ => return false,
    }
    match (a.is_object(), b.is_object()) {
        (true, true) => same_fields(a, b),
        (false, false) => super::node::equal_scalars(a, b),
        _ => false,
    }
}

fn same_fields(l: V<'_>, r: V<'_>) -> bool {
    let (lf, rf) = (result_fields(l), result_fields(r));
    let mut same = true;
    l.each(&mut |k, v| {
        same = same && (skipped_in(l, lf, k, false) || same_value(v, r.get(k)));
    });
    r.each(&mut |k, _| {
        same = same && (skipped_in(r, rf, k, false) || l.get(k).is_some());
    });
    same
}

fn is_compared(c: &Check<'_>, node: V<'_>, fields: Option<&Fields>, name: &str) -> bool {
    if matches!(name, "children" | "caption" | "id") {
        return false;
    }
    if name == "data" && !super::unhosted_fields::holds_foreign_data(node, c.identity_v1.is_some())
    {
        return false;
    }
    if name == "title" {
        return title(node).is_none();
    }
    !node.is_object() || !skipped_in(node, fields, name, c.span_marks)
}

/// The id of `node`, or of the node of the tree that it frames.
fn own_id(node: V<'_>) -> usize {
    match node {
        V::Frame(frame) => id(frame.node),
        _ => id(node),
    }
}

/// C2-W-136: the `attrs` of `e` without the keys the writer reported and did not write.
fn written_attrs(w: &Writer<'_>, e: V<'_>) -> Option<Value> {
    let a = e.get("attrs")?;
    let Some(keys) = w.sp.lost_keys.get(&own_id(e)) else {
        return Some(a.to_value());
    };
    let mut rest = a.to_value().as_object()?.clone();
    let kept: Vec<Value> = super::node::key_values(e)
        .into_iter()
        .filter(|(k, _)| !keys.iter().any(|x| x == k))
        .map(|(k, v)| serde_json::json!([k, v]))
        .collect();
    let empty = kept.is_empty();
    if empty {
        rest.remove("keyValues");
    } else {
        rest.insert("keyValues".into(), Value::Array(kept));
    }
    let no_classes = super::node::classes(e).is_empty();
    if rest.get("id").is_none() && no_classes && empty {
        return None;
    }
    Some(Value::Object(rest))
}

/// Whether the field `name` of `e` reads back as `other`, the same field of the parse.
fn field_differs(w: &Writer<'_>, e: V<'_>, name: &str, field: V<'_>, other: Option<V<'_>>) -> bool {
    if name == "attrs" && w.sp.lost_keys.contains_key(&own_id(e)) {
        return written_attrs(w, e).is_some_and(|v| !same_value(V::Json(&v), other));
    }
    !same_value(field, other)
}

/// [`differing_field`] of two typed nodes, their fields zipped; `None` for two node types.
fn differing_node_field(
    w: &Writer<'_>,
    c: &Check<'_>,
    e: V<'_>,
    a: V<'_>,
) -> Option<Option<&'static str>> {
    let (V::Node(x), V::Node(y)) = (e, a) else {
        return None;
    };
    // Two nodes of one type share their result fields.
    let fields = result_fields(e);
    let (mut first, mut extra) = (None, None);
    let zipped = x.view_zip(y, &mut |name, field, other| match field {
        Some(field) => {
            if first.is_none()
                && is_compared(c, e, fields, name)
                && field_differs(w, e, name, field, other)
            {
                first = Some(name);
            }
        }
        None => {
            if extra.is_none() && is_compared(c, a, fields, name) {
                extra = Some(name);
            }
        }
    });
    zipped.then(|| first.or(extra))
}

/// The name of the first field in which `e` and `a` differ.
fn differing_field(w: &Writer<'_>, c: &Check<'_>, e: V<'_>, a: V<'_>) -> Option<String> {
    if !(e.is_object() && a.is_object()) {
        return None;
    }
    // C2-W-011: empty brackets spell a decorative image without a loss.
    if kind(e) == NodeKind::Image && has(e, "decorative") && super::node::trees_equal(e, a) {
        return None;
    }
    if kind(e) == NodeKind::SmartPunctuation
        && kind(a) == NodeKind::SmartPunctuation
        && s(e, "kind") != s(a, "kind")
    {
        return Some("kind".to_string());
    }
    if let Some(name) = differing_node_field(w, c, e, a) {
        return name.map(str::to_string);
    }
    differing_field_generic(w, c, e, a)
}

fn differing_field_generic(w: &Writer<'_>, c: &Check<'_>, e: V<'_>, a: V<'_>) -> Option<String> {
    let (ef, af) = (result_fields(e), result_fields(a));
    let mut first = None;
    e.each(&mut |name, field| {
        if first.is_some() || !is_compared(c, e, ef, name) {
            return;
        }
        if field_differs(w, e, name, field, a.get(name)) {
            first = Some(name);
        }
    });
    if let Some(name) = first {
        return Some(name.to_string());
    }
    let mut extra = None;
    a.each(&mut |name, _| {
        if extra.is_none() && e.get(name).is_none() && is_compared(c, a, af, name) {
            extra = Some(name.to_string());
        }
    });
    extra
}

fn change_form<'t>(c: &mut Check<'t>, node: N<'t>) {
    c.forms.push(node);
    c.respelled.insert(id(node));
}

fn mark(c: &mut Check<'_>, node: V<'_>, at: usize, escaped: bool) {
    c.marks.entry(id(node)).or_default().insert(at, escaped);
    if !escaped {
        c.bared.push((id(node), at));
    }
}

#[cfg(test)]
#[path = "check/tests/probe_batch_takes_test.rs"]
mod probe_batch_takes_test;

#[cfg(test)]
#[path = "check/tests/resync_break_test.rs"]
mod resync_break_test;

#[cfg(test)]
#[path = "check/tests/caret_link_test.rs"]
mod caret_link_test;

#[cfg(test)]
#[path = "check/tests/map_written_once_test.rs"]
mod map_written_once_test;

#[cfg(test)]
#[path = "check/tests/note_scan_test.rs"]
mod note_scan_test;
