//! Reading a written group back and comparing it with the blocks it was written
//! from.

#[cfg(test)]
use super::REPAIR_PARSES;
use super::check::{Check, Chunk, compare_blocks, escape_at, escape_openers};
use super::node::{N, children, id, kind, text};
use super::state::Writer;
use super::{blocks, check, counter, extension, group_source, kinds, node};
use crate::hash::AddrMap;
use crate::view::{Arr, V};
use crate::write::grammar::{self, byte, ch};
use std::collections::HashSet;

#[derive(Clone, Copy)]
pub(super) struct GroupReads<'s> {
    pub(super) kept: &'s typed_arena::Arena<Chunk>,
    pub(super) reads: &'s Reads<'s>,
}

impl<'s> GroupReads<'s> {
    pub(super) const fn round(self) -> Round<'s> {
        Round {
            chunks: self.kept,
            reads: self.reads,
            last: None,
            try_authored: false,
            source: None,
            equal: false,
            repeated: false,
        }
    }

    /// The lint walk borrows the same tree as the group comparison. A group
    /// above the cache budget keeps its temporary tree only for this walk.
    pub(super) fn lint_tree(
        self,
        w: &mut Writer<'_>,
        source: String,
        group: Arr<'_>,
        first: bool,
        visit: impl for<'a> FnOnce(&mut Writer<'_>, &str, V<'a>),
    ) -> bool {
        if let Some((source, tree)) = self.reads.get(w, &source) {
            visit(w, source, tree);
        } else if super::stage_b::may_parse(w, group, first) {
            self.round().read(w, source, visit);
        } else {
            return false;
        }
        true
    }

    /// `then` of the parse of `text`, read through the kept parses and counted as a parse.
    pub(super) fn read<R>(
        self,
        w: &mut Writer<'_>,
        text: String,
        then: impl FnOnce(&mut Writer<'_>, V<'_>) -> R,
    ) -> R {
        self.round().read(w, text, |w, _, parsed| then(w, parsed))
    }

    /// Charges a parse of `text` whose result is known. The kept parses then hold `text` as [`Self::read`] leaves it,
    /// so no later charge differs (C2-W-133).
    pub(super) fn charge(self, w: &mut Writer<'_>, text: String) {
        count_read(w, &text);
        let round = self.round();
        if !self.reads.holds(&text) && round.keeps(&text) {
            let chunk = round.alloc(text);
            self.reads.insert(chunk.text(), Kept::Charged(chunk));
        }
    }
}

/// A kept text: its parse, or the charged text that nothing has asked to parse yet.
#[derive(Clone, Copy)]
enum Kept<'k> {
    Parsed(V<'k>),
    Charged(&'k Chunk),
}

/// The parses of the rounds by their text: a write the rounds try again reads as before.
#[derive(Default)]
pub(super) struct Reads<'k> {
    /// Searched in order while short; the map holds them all once it is not.
    list: std::cell::RefCell<Vec<(&'k str, Kept<'k>)>>,
    by_text: std::cell::RefCell<std::collections::HashMap<&'k str, Kept<'k>>>,
    /// The characters of the chunks held by the arena these parses live in.
    pub(super) chars: std::cell::Cell<usize>,
    /// `chars` when the current group started.
    pub(super) base: std::cell::Cell<usize>,
    /// Whether a parse reads back as the group, by the parse's source, the group's first node and length, and
    /// whether span marks are compared.
    equal: std::cell::RefCell<AddrMap<(usize, usize, usize, bool), bool>>,
}

pub(super) const LISTED_READS: usize = 8;

impl<'k> Reads<'k> {
    /// The characters the current group added.
    fn added(&self) -> usize {
        self.chars.get() - self.base.get()
    }

    /// The kept parse of `text`. It costs no charge.
    pub(super) fn get(&self, w: &Writer<'_>, text: &str) -> Option<(&'k str, V<'k>)> {
        let (source, kept) = self.kept(text)?;
        let parsed = match kept {
            Kept::Parsed(parsed) => parsed,
            Kept::Charged(chunk) => {
                let parsed = chunk.read(w, Some(&w.link_keys));
                self.replace(source, Kept::Parsed(parsed));
                parsed
            }
        };
        Some((source, parsed))
    }

    /// Whether `text` has a kept parse or was charged for one.
    pub(super) fn holds(&self, text: &str) -> bool {
        self.kept(text).is_some()
    }

    fn kept(&self, text: &str) -> Option<(&'k str, Kept<'k>)> {
        let list = self.list.borrow();
        if list.len() <= LISTED_READS {
            return list.iter().find(|(source, _)| *source == text).copied();
        }
        let (&source, &kept) = self.by_text.borrow().get_key_value(text)?;
        Some((source, kept))
    }

    fn replace(&self, text: &'k str, kept: Kept<'k>) {
        let mut list = self.list.borrow_mut();
        if list.len() > LISTED_READS {
            self.by_text.borrow_mut().insert(text, kept);
        } else if let Some(entry) = list.iter_mut().find(|(source, _)| *source == text) {
            entry.1 = kept;
        }
    }

    fn insert(&self, source: &'k str, kept: Kept<'k>) {
        let mut list = self.list.borrow_mut();
        list.push((source, kept));
        if list.len() > LISTED_READS {
            let mut map = self.by_text.borrow_mut();
            if map.is_empty() {
                map.extend(list.iter().copied());
            } else {
                map.insert(source, kept);
            }
        }
    }
}

/// The characters of parses the rounds of one group add to those kept to read again; the rounds past it keep
/// theirs for one round only.
pub(super) const MAX_KEPT_READ_CHARS: usize = 1 << 18;

/// The parses of one repair round: the last one is read by the loss report and the prune.
pub(super) struct Round<'s> {
    pub(super) chunks: &'s typed_arena::Arena<Chunk>,
    pub(super) reads: &'s Reads<'s>,
    pub(super) last: Option<V<'s>>,
    /// The first parse of this round can settle an authored paragraph.
    pub(super) try_authored: bool,
    /// The source `last` was parsed from.
    pub(super) source: Option<&'s str>,
    /// The last read-back parse was already proved equal to the group.
    pub(super) equal: bool,
    /// Whether this is a round that adds what the parse before asked for. Its comparison goes on where the parse realigns (carve#7899).
    pub(super) repeated: bool,
}

impl<'s> Round<'s> {
    fn known(&self, w: &mut Writer<'_>, text: &str) -> Option<(&'s str, V<'s>)> {
        let (source, parsed) = self.reads.get(w, text)?;
        count_read(w, source);
        Some((source, parsed))
    }

    fn keeps(&self, text: &str) -> bool {
        self.reads.added().saturating_add(text.len()) <= MAX_KEPT_READ_CHARS
    }

    fn alloc(&self, text: String) -> &'s Chunk {
        self.reads
            .chars
            .set(self.reads.chars.get().saturating_add(text.len()));
        self.chunks.alloc(Chunk::new(text))
    }

    /// The parse of `text`, counted toward the repair limit whether or not it was read before.
    fn parse(&self, w: &mut Writer<'_>, text: String) -> (&'s str, V<'s>) {
        if let Some(read) = self.known(w, &text) {
            return read;
        }
        let chunk = self.alloc(text);
        let parsed = chunk.parse(w);
        self.reads.insert(chunk.text(), Kept::Parsed(parsed));
        (chunk.text(), parsed)
    }

    /// `then` of the parse of `text`; past the kept characters the parse is dropped behind it.
    pub(super) fn read<R>(
        &self,
        w: &mut Writer<'_>,
        text: String,
        then: impl FnOnce(&mut Writer<'_>, &str, V<'_>) -> R,
    ) -> R {
        if let Some((source, parsed)) = self.known(w, &text) {
            return then(w, source, parsed);
        }
        if self.keeps(&text) {
            let (source, parsed) = self.parse(w, text);
            return then(w, source, parsed);
        }
        let chunk = Chunk::new(text);
        let parsed = chunk.parse(w);
        then(w, chunk.text(), parsed)
    }
}

/// A parse taken again, counted as the parse was.
pub(super) fn count_read(w: &mut Writer<'_>, text: &str) {
    w.parses += 1;
    w.work_chars = w.work_chars.saturating_add(text.len());
}

pub(super) fn compare_group<'t>(
    w: &mut Writer<'t>,
    doc: N<'t>,
    group: Arr<'t>,
    first: bool,
    round: &mut Round<'_>,
) -> Check<'t> {
    #[cfg(test)]
    REPAIR_PARSES.with(|count| count.set(count.get() + 1));
    let (source, parsed) = round.parse(w, group_source(w, first));
    round.last = Some(parsed);
    round.source = Some(source);
    let mut c = Check {
        procedure: check::RepairProcedure::StageB,
        source: Some(source.into()),
        identity_v1: w.identity_v1.then_some(()),
        round: if round.repeated {
            check::RoundKind::Repeated
        } else {
            check::RoundKind::Ordinary
        },
        group_end: check::last_text(group.last()).map(id),
        ..Check::default()
    };
    let actual = children(parsed);
    let asked = (
        source.as_ptr() as usize,
        group.first().map_or(0, id),
        group.len(),
        w.unmarked,
    );
    let known = round.reads.equal.borrow().get(&asked).copied();
    round.equal = known.unwrap_or_else(|| {
        let equal = group.len() == actual.len()
            && (group.iter().zip(actual)).all(|(node, read)| same_as_written(w, node, read));
        round.reads.equal.borrow_mut().insert(asked, equal);
        equal
    });
    if !round.equal {
        compare_unequal(w, &mut c, (group, doc), actual);
    }
    // With no reported construct or escape, the first spelling offers no
    // missing opener for the authored shortcut to recover.
    if !round.equal
        && round.try_authored
        && c.constructs.len() <= 1
        && (!c.constructs.is_empty() || !c.escapes.is_empty())
    {
        round.try_authored = false;
        if let Some(lines) = counter::authored_capped_paragraph(
            w,
            doc,
            group,
            parsed,
            first,
            GroupReads {
                kept: round.chunks,
                reads: round.reads,
            },
        ) {
            w.lines = lines;
            w.settlement.authored_counter = true;
            round.equal = true;
            return Check::default();
        }
    }
    escape_openers(w, &mut c, parsed, if first { 1 } else { 2 });
    check::place_opened_line_escapes(w, &mut c);
    round.equal =
        round.equal || misses_only_blanks(w, &c, group) || misses_only_known_losses(w, &c, group);
    c
}

/// Compares the blocks of `group`, and keeps what no spelling of them gives back.
fn compare_unequal<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    (group, doc): (Arr<'t>, N<'t>),
    actual: Arr<'_>,
) {
    check::count_open_above(w, group);
    compare_blocks(w, c, group, actual, doc);
    for &(node, at) in &c.unread {
        w.sources.unread.entry(id(node)).or_insert(at);
    }
}

/// C2-W-117: whether the comparison ran to its end and found no difference but the losses of blocks that are reported
/// already. It reads each lost hard break of a cell as the no-break space it is written as.
fn misses_only_known_losses(w: &Writer<'_>, c: &Check<'_>, group: Arr<'_>) -> bool {
    !w.sp.lost.is_empty()
        && c.stop_node.is_none()
        && c.asks_nothing()
        && (c.known_losses > 0 || check::holds_lost_hard_break(w, group))
}

/// Whether `read` is the node that the spelling of `node` stands for, whose losses are reported.
fn same_as_written(w: &Writer<'_>, node: V<'_>, read: V<'_>) -> bool {
    let same = |node: V<'_>| {
        if !w.sp.lost.is_empty() {
            node::written_equal(node, read, w.unmarked)
        } else if w.unmarked {
            node::unmarked_trees_equal(node, read)
        } else {
            node::trees_equal(node, read)
        }
    };
    // C2-X-023: a source form reads back as the core node it spells.
    same(node)
        || extension::with_core_sources(w, node, read).is_some_and(|core| same(V::Json(&core)))
}

/// [`same_as_written`], or equal but for what the writer reports on every spelling.
pub(super) fn reads_back(w: &Writer<'_>, node: V<'_>, read: V<'_>) -> bool {
    same_as_written(w, node, read) || writer_equal(w, node, read)
}

/// C2-W-088: whether the candidate misses nothing but breaks and blanks that no spelling keeps.
fn misses_only_blanks<'t>(w: &mut Writer<'t>, c: &Check<'t>, group: Arr<'t>) -> bool {
    let is_unread = c.inline_context.lost_blanks || !c.unread.is_empty();
    (is_unread && c.stop_node.is_none() && c.asks_nothing()) || reads_back_but_for_cr(w, c, group)
}

/// C2-W-016: a lone CR that ends the group has no spelling, so a candidate that misses nothing else reads back as far
/// as any can. The CR is reported once.
fn reads_back_but_for_cr<'t>(w: &mut Writer<'t>, c: &Check<'t>, group: Arr<'t>) -> bool {
    let Some((text, at)) = check::terminal_cr_loss(c, group) else {
        return false;
    };
    super::state::lose_at(w, text, Some("value"), Some(at));
    w.settlement.terminal_cr = Some((id(text), at));
    true
}

pub(super) fn written_text<'t>(w: &mut Writer<'t>, group: Arr<'t>, first: bool) -> String {
    w.lines.clear();
    w.lead = None;
    w.lead_skip = 0;
    w.clear_starts();
    blocks::write_blocks(w, group, "", 0, false);
    group_source(w, first)
}

/// Whether the parse `doc` holds the blocks of `group`.
pub(super) fn reads_as(w: &Writer<'_>, group: Arr<'_>, doc: V<'_>) -> bool {
    let parsed = children(doc);
    parsed.len() == group.len() && group.iter().zip(parsed).all(|(e, a)| writer_equal(w, e, a))
}

/// The escapes of `c` that report a kind (C2-W-088).
fn kind_escapes<'t>(w: &Writer<'t>, c: &Check<'t>) -> Vec<(N<'t>, usize)> {
    let trials: HashSet<(usize, usize)> = c.trials.iter().map(|(n, at)| (id(n), *at)).collect();
    // CC-1568: a backslash of a C2-W-125 closer repair gives no kind.
    c.escapes
        .iter()
        .filter(|(n, at)| {
            let key = (id(n), *at);
            (!trials.contains(&key)
                || text(*n).as_bytes().get(*at) == Some(&byte::TICK)
                || c.line_kinds.contains(&key))
                && !c.own_escapes.contains(&key)
                && !c.text_braces.contains(&key)
                && (!c.closers.contains(&key) || {
                    w.closer_kinds_asked.set(true);
                    w.closer_kinds
                })
        })
        .copied()
        .collect()
}

pub(super) fn escape_kinds<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, group: Arr<'t>) {
    let reported = kind_escapes(w, c);
    if reported.is_empty() {
        return;
    }
    let blocks = kinds::KindBlocks::new(w, group);
    // A comment closer may be reported while the same round repairs its
    // opener. Once the opening brace is escaped, the closer is ordinary text;
    // it does not report an independent `#` or `%` kind (C2-W-088).
    let comment_openers = reported_comment_openers(&blocks, &reported);
    let mut done = HashSet::new();
    let mut bracket_reported = false;
    for (node, at) in reported {
        let Some(block) = blocks.block_of(node) else {
            continue;
        };
        if reported_comment_closer(&comment_openers, block, node, at) {
            c.drop_escapes(id(node), at);
            continue;
        }
        let behind_row = c.line_kinds.contains(&(id(node), at));
        let line = behind_row
            || c.line_escapes.contains(&(id(node), at))
            || blocks.starts_line_brace(node, at);
        let Some(key) = blocks.key(node, at, line) else {
            continue;
        };
        if !done.insert((block, key.clone())) {
            continue;
        }
        bracket_reported |= key == "[";
        let star = key.starts_with(ch::STRONG) && key.len() == 1 && !blocks.has_reference(block);
        for (n, offset) in blocks.openers(block, &key) {
            w.reported.openers.insert((id(n), offset));
            if star {
                w.reported.stars.insert((id(n), offset));
            }
            if escape_at(w, c, n, offset) && behind_row {
                c.line_kinds.insert((id(n), offset));
            }
        }
    }
    w.bracket_kind_reported |= bracket_reported;
}

pub(super) fn reported_comment_openers<'t>(
    blocks: &kinds::KindBlocks<'t>,
    reported: &[(N<'t>, usize)],
) -> HashSet<(usize, u8)> {
    reported
        .iter()
        .filter_map(|(node, at)| {
            let mark = grammar::comment_mark(&blocks.key(*node, *at, false)?)?;
            Some((blocks.block_of(*node)?, mark))
        })
        .collect()
}

pub(super) fn reported_comment_closer(
    openers: &HashSet<(usize, u8)>,
    block: usize,
    node: N<'_>,
    at: usize,
) -> bool {
    let value = text(node).as_bytes();
    value.get(at).is_some_and(|&mark| {
        grammar::COMMENT_MARKS.has(mark)
            && value.get(at + 1) == Some(&byte::RBRACE)
            && openers.contains(&(block, mark))
    })
}

// C2-A-161 can coalesce adjacent text nodes. Dropping standard data and
// atom attributes cannot add or remove a non-text child. Check that
// invariant before copying an entire rejected group for normalization.
// Source extensions may substitute a core tree, and include children
// are resolution results, so those subtrees require the full comparison.
// The joined value of the text children is as invariant.
pub(super) fn different_children(expected: V<'_>, actual: V<'_>) -> bool {
    use crate::ast::NodeKind;
    let host = kind(expected);
    if matches!(
        host,
        NodeKind::BlockExtension
            | NodeKind::InlineExtension
            | NodeKind::Include
            | NodeKind::Unknown
    ) {
        return false;
    }
    if host != kind(actual) {
        return true;
    }
    let structural = |n: &V<'_>| kind(*n) != NodeKind::Text;
    let mut read = children(actual).iter().filter(structural);
    for child in children(expected).iter().filter(structural) {
        let Some(other) = read.next() else {
            return true;
        };
        if different_children(child, other) {
            return true;
        }
    }
    if read.next().is_some() || !text_bytes(expected).eq(text_bytes(actual)) {
        return true;
    }
    matches!((node::caption(expected), node::caption(actual)),
        (Some(own), Some(other)) if different_children(own, other))
}

fn text_bytes(parent: V<'_>) -> impl Iterator<Item = u8> {
    let texts = children(parent)
        .iter()
        .filter(|n| kind(*n) == crate::ast::NodeKind::Text);
    texts.flat_map(|n| text(n).bytes())
}

pub(super) fn writer_equal(w: &Writer<'_>, expected: V<'_>, actual: V<'_>) -> bool {
    if node::trees_equal(expected, actual) || extension::source_core_equivalent(w, expected, actual)
    {
        return true;
    }
    if different_children(expected, actual) {
        return false;
    }
    // C2-I-036, C2-W-117: the writer leaves the attributes of a no-host atom out and reports them.
    if node::holds_atom_attributes(expected) {
        let bare = node::without_atom_attributes(expected);
        return writer_equal(w, (&bare).into(), actual);
    }
    if !node::holds_standard_data(expected, w.identity_v1) {
        return cores_equal(w, expected, actual);
    }
    let plain = node::without_standard_data(expected, w.identity_v1);
    node::trees_equal(&plain, actual) || cores_equal(w, (&plain).into(), actual)
}

pub(super) fn cores_equal(w: &Writer<'_>, expected: V<'_>, actual: V<'_>) -> bool {
    extension::with_core_sources(w, expected, actual).is_some_and(|e| node::trees_equal(&e, actual))
}
