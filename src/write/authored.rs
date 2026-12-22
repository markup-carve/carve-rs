//! The authored-source fallback: verbatim references and authored blocks taken
//! from the source a tree was read from.

use super::check::exhausted;
use super::node::{N, children, has, id, span};
use super::state::Writer;
use super::{GroupReads, blocks, group_source, node, reads_as, reset_lines, scope, written_text};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::grammar::{self, byte, ch};
use crate::write::node::kind;
use std::collections::HashSet;

/// Past this many references a group whose verbatim texts do not read back together keeps the rest from the tree.
pub(super) const MAX_VERBATIM_TRIALS: usize = 32;

/// C2-W-075, C2-W-088 (carve-js `takeVerbatimReferences`): after the rounds, which wrote every reference from the
/// tree, the group's references take their verbatim text together where the group reads back with them, and
/// otherwise one by one in document order; the others keep their spelling from the tree.
pub(super) fn take_verbatim_references<'t>(
    w: &mut Writer<'t>,
    group: Arr<'t>,
    (first, reported): (bool, usize),
    cache: GroupReads<'_>,
) {
    if w.authored_counter_settled {
        return;
    }
    if !w.tree_refs || w.lines.is_empty() {
        return;
    }
    let references = verbatim_references(w, group);
    if references.is_empty() {
        return;
    }
    let tree = w.lines.clone();
    // With `known`, the lines of the rounds read back, so the same lines need no parse.
    let reads = |w: &mut Writer<'t>, known: bool| {
        reset_lines(w);
        blocks::write_blocks(w, group, "", 0, false);
        if known && w.lines == tree {
            return true;
        }
        let text = written_text(w, group, first);
        cache.read(w, text, |w, doc| reads_as(w, group, doc))
    };
    w.tree_refs = false;
    w.tree_ref_ids.clear();
    if w.sp.losses.len() != reported {
        // C2-W-075 (carve-js `settleLosses`): a loss of the rounds is provisional where the group written with
        // every verbatim text reads back.
        if reads(w, false) {
            w.sp.losses.truncate(reported);
        } else {
            w.lines = tree;
        }
    } else if !reads(w, true) {
        w.tree_ref_ids.extend(references.iter().map(|&n| id(n)));
        for &n in references.iter().take(MAX_VERBATIM_TRIALS) {
            if exhausted(w) {
                break;
            }
            w.tree_ref_ids.remove(&id(n));
            if !reads(w, true) {
                w.tree_ref_ids.insert(id(n));
            }
        }
        if w.tree_ref_ids.len() == references.len() {
            w.lines = tree;
        } else {
            reset_lines(w);
            blocks::write_blocks(w, group, "", 0, false);
        }
    }
    w.tree_ref_ids.clear();
    w.tree_refs = true;
}

/// C2-W-075: a kind round can stop at a missing tree-spelled reference without recording a loss. If the
/// verbatim reference form reads back, it needs no reported-opener pass. The final restoration still runs after
/// the C2-W-146 pair test.
pub(super) fn take_authored_blocks<'t>(
    w: &mut Writer<'t>,
    group: Arr<'t>,
    (first, reported): (bool, usize),
    cache: GroupReads<'_>,
) {
    if w.sp.losses.len() == reported || w.authored.is_none() || w.lines.is_empty() {
        return;
    }
    let omitted: HashSet<_> =
        w.sp.losses
            .iter()
            .skip(reported)
            .filter(|loss| loss.step.as_deref() == Some("/title"))
            .filter_map(|loss| loss.node)
            .collect();
    let titles = OmittedTitles::new(group, omitted);
    let lost: HashSet<usize> =
        w.sp.losses
            .get(reported..)
            .unwrap_or_default()
            .iter()
            .filter_map(|l| l.node)
            .collect();
    let mut failing = authored_leaves(group, Some(&lost));
    failing.retain(|n| !titles.owners.contains(&id(*n)));
    if failing.is_empty() {
        return;
    }
    let failing_ids: HashSet<usize> = failing.iter().map(|&n| id(n)).collect();
    let rest: Vec<N<'t>> = authored_leaves(group, None)
        .into_iter()
        .filter(|&n| !failing_ids.contains(&id(n)) && !titles.owners.contains(&id(n)))
        .collect();
    let lines = w.lines.clone();
    let losses = w.sp.losses.len();
    let mut tested = None;
    if authored_reads_back(w, (group, first), &failing, &mut tested, cache, &titles)
        || authored_reads_back(w, (group, first), &rest, &mut tested, cache, &titles)
        || lazy_lines_read_back(w, (group, first), &[failing, rest].concat(), cache, &titles)
        || authored_group_reads_back(w, (group, first), cache, &titles)
    {
        let retained: Vec<_> =
            w.sp.losses
                .drain(reported..losses)
                .filter(|loss| loss.step.as_deref() == Some("/title"))
                .collect();
        w.sp.losses.truncate(reported);
        w.sp.losses.extend(retained);
    } else {
        w.sp.losses.truncate(losses);
        w.lines = lines;
    }
    w.authored_leaves.clear();
    w.authored_starts.clear();
}

/// Writes `leaves` as authored one more at a time, keeping the earlier ones, and tells whether a state reads back;
/// the lines of that state stay written.
fn authored_reads_back<'t>(
    w: &mut Writer<'t>,
    (group, first): (Arr<'t>, bool),
    leaves: &[N<'t>],
    tested: &mut Option<Vec<String>>,
    cache: GroupReads<'_>,
    titles: &OmittedTitles,
) -> bool {
    let mut trials = 0;
    for &leaf in leaves {
        if trials >= MAX_VERBATIM_TRIALS {
            return false;
        }
        let Some(content) = authored_content(w, leaf) else {
            continue;
        };
        w.authored_leaves.insert(id(leaf), content);
        reset_lines(w);
        blocks::write_blocks(w, group, "", 0, false);
        // A block whose authored source is its spelling changes no byte, so the state is the one tested before.
        if tested.as_ref() == Some(&w.lines) {
            continue;
        }
        *tested = Some(w.lines.clone());
        trials += 1;
        let text = written_text(w, group, first);
        if titles.read(w, group, text, cache) == Readback::Equal {
            return true;
        }
    }
    false
}

/// A lazy line of an authored paragraph can start a block at the writer's content column. The authored prefixes of
/// one more paragraph at a time are kept on the lines the leaf trials left; the lines that read back stay written.
fn lazy_lines_read_back<'t>(
    w: &mut Writer<'t>,
    (group, first): (Arr<'t>, bool),
    leaves: &[N<'t>],
    cache: GroupReads<'_>,
    titles: &OmittedTitles,
) -> bool {
    let lazy: Vec<_> = leaves
        .iter()
        .filter_map(|&leaf| lazy_lines(w, leaf))
        .collect();
    let written = w.lines.clone();
    for (index, lines) in lazy.iter().enumerate() {
        for (at, line) in lines {
            if let Some(place) = w.lines.get_mut(*at) {
                place.clone_from(line);
            }
        }
        // C2-W-133: the last trial takes all remaining paragraphs.
        if index + 1 < lazy.len() && index + 1 >= MAX_LAZY_TRIALS {
            continue;
        }
        if titles.read(w, group, group_source(w, first), cache) == Readback::Equal {
            return true;
        }
    }
    w.lines = written;
    false
}

const MAX_LAZY_TRIALS: usize = 8;

/// The lines of an authored paragraph that its source indents less than `w.lines` does, each with its place there.
fn lazy_lines(w: &Writer<'_>, leaf: N<'_>) -> Option<Vec<(usize, String)>> {
    let content = w.authored_leaves.get(&id(leaf))?;
    let kids = children(leaf);
    // The indentation inside a braced comment is its content, not a prefix of the paragraph.
    if kind(leaf) != NodeKind::Paragraph || !braced_comment_continuation_lines(kids).is_empty() {
        return None;
    }
    let start = *w.authored_starts.get(&id(leaf))?;
    let source = w.authored.as_deref()?;
    let raw = source.get(span(kids.first()?)?.0..span(kids.last()?)?.1)?;
    let lines: Vec<_> = raw
        .lines()
        .zip(content.lines())
        .enumerate()
        .skip(1)
        .filter_map(|(at, (raw, line))| {
            let raw = raw.trim_end_matches([' ', '\t']);
            let written = w.lines.get(start + at)?;
            (!line.is_empty()
                && raw.len() < written.len()
                && raw.ends_with(line)
                && written.ends_with(line))
            .then(|| (start + at, raw.to_string()))
        })
        .collect();
    (!lines.is_empty()).then_some(lines)
}

/// How a source candidate reads. C2-W-161: an effective plus form counts only while another spelling remains.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Readback {
    Equal,
    PlusForm,
    Other,
}

/// C2-W-040 omits just the title. Track the ancestors once so that
/// unrelated subtrees retain all the normal writer equivalences.
struct OmittedTitles {
    owners: HashSet<usize>,
    ancestors: HashSet<usize>,
    quoted: Vec<std::ops::Range<usize>>,
}

impl OmittedTitles {
    fn new(group: Arr<'_>, owners: HashSet<usize>) -> Self {
        let mut titles = Self {
            owners,
            ancestors: HashSet::new(),
            quoted: Vec::new(),
        };
        if !titles.owners.is_empty() {
            for node in group {
                titles.collect(node);
            }
            titles.quoted.sort_unstable_by_key(|r| r.start);
        }
        titles
    }

    fn collect(&mut self, n: N<'_>) -> bool {
        let mut affected = self.owners.contains(&id(n));
        if affected
            && let Some(title) = node::title(n)
            && let Some((start, _)) = title.first().and_then(span)
            && let Some((_, end)) = title.last().and_then(span)
        {
            self.quoted
                .push(start.saturating_sub(1)..end.saturating_add(1));
        }
        node::for_each_slot(n, false, &mut |kids, _, _| {
            for child in kids {
                affected |= self.collect(child);
            }
        });
        if affected {
            self.ancestors.insert(id(n));
        }
        affected
    }

    fn read<'t>(
        &self,
        w: &mut Writer<'t>,
        group: Arr<'t>,
        text: String,
        cache: GroupReads<'_>,
    ) -> Readback {
        let plus = !crate::block::plus::attached(&text).is_empty();
        match cache.read(w, text, |w, doc| self.reads_back(w, group, doc)) {
            true if plus => Readback::PlusForm,
            true => Readback::Equal,
            false => Readback::Other,
        }
    }

    fn reads_back(&self, w: &Writer<'_>, group: Arr<'_>, doc: V<'_>) -> bool {
        if self.owners.is_empty() {
            return reads_as(w, group, doc);
        }
        self.list_equal(w, group, children(doc))
    }

    fn list_equal(&self, w: &Writer<'_>, expected: Arr<'_>, actual: Arr<'_>) -> bool {
        expected.len() == actual.len()
            && expected
                .iter()
                .zip(actual)
                .all(|(a, b)| self.equal(w, a, b))
    }

    fn equal(&self, w: &Writer<'_>, a: V<'_>, b: V<'_>) -> bool {
        if !self.ancestors.contains(&id(a)) {
            return super::compare::writer_equal(w, a, b);
        }
        let omitted = self.owners.contains(&id(a));
        let fields = node::result_fields(a);
        let mut count = 0;
        let mut same = true;
        a.each(&mut |key, value| {
            if (omitted && key == "title") || node::skipped_in(a, fields, key, false) {
                return;
            }
            count += 1;
            same = same
                && b.get(key)
                    .is_some_and(|other| self.field_equal(w, value, other));
        });
        let mut other = 0;
        let fields = node::result_fields(b);
        b.each(&mut |key, _| other += usize::from(!node::skipped_in(b, fields, key, false)));
        same && count == other
    }

    fn field_equal(&self, w: &Writer<'_>, a: V<'_>, b: V<'_>) -> bool {
        if let (Some(left), Some(right)) = (a.as_array(), b.as_array())
            && left.iter().any(|child| self.ancestors.contains(&id(child)))
        {
            return self.list_equal(w, left, right);
        }
        if a.is_object() && self.ancestors.contains(&id(a)) {
            return self.equal(w, a, b);
        }
        node::trees_equal(a, b)
    }

    fn source(&self, raw: &str, start: usize, end: usize) -> Option<String> {
        if self.quoted.len() != self.owners.len() {
            return None;
        }
        let mut at = start;
        let mut text = String::new();
        for range in &self.quoted {
            let quoted = raw.get(range.clone())?;
            if !quoted.starts_with('"') || !quoted.ends_with('"') {
                return None;
            }
            text.push_str(raw.get(at..range.start)?.trim_end_matches([' ', '\t']));
            at = range.end;
        }
        text.push_str(raw.get(at..end)?);
        Some(text.replace("\r\n", "\n"))
    }
}

/// C2-W-088 (carve-js `authoredGroupReadsBack`): where no state of authored leaf content reads back, as where a
/// lazy line keeps no container prefix the content can carry, the group takes its whole authored source. A line
/// keeps the written spelling where only one blank run differs. True when it reads back; its lines stay written.
fn authored_group_reads_back<'t>(
    w: &mut Writer<'t>,
    (group, first): (Arr<'t>, bool),
    cache: GroupReads<'_>,
    titles: &OmittedTitles,
) -> bool {
    let Some(authored) = authored_group_source(w, group, titles) else {
        return false;
    };
    let lines: Vec<&str> = authored
        .strip_suffix('\n')
        .unwrap_or(&authored)
        .split('\n')
        .collect();
    let previous = std::mem::take(&mut w.lines);
    let same_count = lines.len() == previous.len();
    w.lines = lines
        .iter()
        .enumerate()
        .map(|(at, line)| {
            let written = same_count.then(|| previous.get(at)).flatten();
            authored_group_line(line, written.map(String::as_str))
        })
        .collect();
    // The authored group may have ended in an unclosed container.
    // Keep trailing written closers when the restored lines still read back.
    let extra = previous.get(w.lines.len()..).unwrap_or_default();
    if !extra.is_empty()
        && extra.iter().all(|line| {
            let run = line.trim_start_matches([' ', '\t', '>']);
            run.len() >= 3 && run.bytes().all(|c| c == b':')
        })
    {
        let len = w.lines.len();
        w.lines.extend_from_slice(extra);
        if titles.read(w, group, group_source(w, first), cache) != Readback::Other {
            return true;
        }
        w.lines.truncate(len);
    }
    // Keeping a plus form here still loses less than the tree.
    titles.read(w, group, group_source(w, first), cache) != Readback::Other
}

/// The source of `group` from its first byte to its last, with CRLF read as LF; `None` where a CR would end a line
/// (C2-W-016).
fn authored_group_source(w: &Writer<'_>, group: Arr<'_>, titles: &OmittedTitles) -> Option<String> {
    let start = span(group.first()?)?.0;
    let end = span(group.last()?)?.1;
    if end <= start {
        return None;
    }
    let authored = titles.source(w.authored.as_deref()?, start, end)?;
    (!ends_line_in_lone_cr(&authored)).then_some(authored)
}

/// One line of an authored group beside the line the writer wrote at its place, if the counts agree.
fn authored_group_line(line: &str, written: Option<&str>) -> String {
    let blanks = [' ', '\t'];
    if let Some(written) = written {
        let core = written.trim_end_matches(blanks);
        // The written line keeps meaningful verbatim blanks at its end.
        if core.len() < written.len() && line.trim_end_matches(blanks).ends_with(core) {
            return line.to_string();
        }
    }
    let trimmed = without_trailing_blanks(line);
    let Some(written) = written else {
        return trimmed;
    };
    let mismatch = trimmed
        .char_indices()
        .zip(written.chars())
        .find(|((_, a), b)| a != b)
        .map_or(trimmed.len().min(written.len()), |((at, _), _)| at);
    if mismatch == 0 {
        return trimmed;
    }
    let tail = |s: &str| {
        s.get(mismatch..)
            .unwrap_or("")
            .trim_start_matches(blanks)
            .to_string()
    };
    if tail(&trimmed) == tail(written) {
        written.to_string()
    } else {
        trimmed
    }
}

/// `line` without its trailing blanks, except one behind an odd run of backslashes, the hard-break spelling.
fn without_trailing_blanks(line: &str) -> String {
    let core = line.trim_end_matches([' ', '\t']);
    let slashes = core.len() - core.trim_end_matches('\\').len();
    if core.len() < line.len() && slashes % 2 == 1 {
        format!("{core} ")
    } else {
        core.to_string()
    }
}

/// The leaf blocks of `group` in document order that can be written as authored and hold a node of `lost` or stand
/// below one; every one for `None`.
pub(super) fn authored_leaves<'t>(group: Arr<'t>, lost: Option<&HashSet<usize>>) -> Vec<N<'t>> {
    let mut found = Vec::new();
    let mut pending: Vec<(N<'t>, bool)> = group.iter().rev().map(|n| (n, false)).collect();
    while let Some((n, below)) = pending.pop() {
        let inside = below || lost.is_none_or(|l| l.contains(&id(n)));
        if node::title(n).is_some() && (inside || lost.is_some_and(|l| holds_lost(n, l))) {
            found.push(n);
        }
        if kind(n) == NodeKind::SnippetDefinition
            && children(n)
                .last()
                .is_some_and(|last| kind(last) == NodeKind::HardBreak)
        {
            continue;
        }
        if matches!(
            kind(n),
            NodeKind::Line
                | NodeKind::SnippetDefinition
                | NodeKind::LeafExtension
                | NodeKind::Paragraph
                | NodeKind::Heading
                | NodeKind::DefinitionTerm
                | NodeKind::CellParagraph
        ) {
            if inside || lost.is_some_and(|l| holds_lost(n, l)) {
                found.push(n);
            }
            continue;
        }
        let mut kids = Vec::new();
        node::for_each_slot(n, true, &mut |slot, _, _| kids.extend(slot.iter()));
        pending.extend(kids.into_iter().rev().map(|k| (k, inside)));
    }
    found
}

/// Whether `block` or a node below it is one of `lost`.
pub(super) fn holds_lost(block: N<'_>, lost: &HashSet<usize>) -> bool {
    let mut pending = vec![block];
    while let Some(n) = pending.pop() {
        if lost.contains(&id(n)) {
            return true;
        }
        node::for_each_slot(n, false, &mut |slot, _, _| pending.extend(slot.iter()));
    }
    false
}

/// C2-W-088: the content of a leaf block as authored, from the source: the byte range of its inline nodes, each line
/// break without the spaces before it and the container prefix behind it, and each CR before an LF dropped (C2-B-010,
/// C2-W-016, C2-W-022, C2-W-079). `None` where it cannot be cut out, and where a lone CR would end a line.
pub(super) fn authored_content(w: &Writer<'_>, leaf: N<'_>) -> Option<String> {
    let source = w.authored.as_deref()?;
    let kids = node::title(leaf).unwrap_or_else(|| children(leaf));
    let from = span(kids.first()?)?.0;
    let to = span(kids.last()?)?.1;
    if to < from {
        return None;
    }
    let decode = |a: usize, b: usize| source.get(a..b).map(|t| t.replace("\r\n", "\n"));
    let breaks = line_breaks(kids);
    // A line break inside a node that holds no break node, as alternative text, loses the prefix of the break before.
    let mut prefixes = LinePrefixes {
        prefix: breaks
            .first()
            .and_then(|&b| break_parts(b, &decode))
            .map(|(_, p, _, _)| p)
            .unwrap_or_default(),
        quotes: quote_depth(source, from),
    };
    let mut text = String::new();
    let mut at = from;
    for &b in &breaks {
        append_authored_break(b, to, &mut at, &mut prefixes, &mut text, &decode)?;
    }
    text.push_str(&prefixes.strip(&decode(at, to)?));
    if ends_line_in_lone_cr(&text) {
        return None;
    }
    let host = AuthoredHost {
        source,
        from,
        prefixes: &prefixes,
    };
    Some(normalize_authored_content(&text, kids, leaf, &host))
}

/// Where a leaf's authored content starts in its source, and the container prefixes its lines drop.
struct AuthoredHost<'a> {
    source: &'a str,
    from: usize,
    prefixes: &'a LinePrefixes,
}

impl AuthoredHost<'_> {
    /// The non-quote host indentation before the first inline node, where no break spelled a prefix.
    fn content_indent(&self) -> usize {
        if !self.prefixes.prefix.is_empty() {
            return 0;
        }
        let head = self.source.get(..self.from).unwrap_or_default();
        let leading = head.rsplit('\n').next().unwrap_or_default();
        after_last_quote_marker(leading, self.prefixes.quotes)
            .encode_utf16()
            .count()
    }
}

/// A list marker can stand before the quote (`- > `), so only the bytes after the last marker and one blank indent.
fn after_last_quote_marker(leading: &str, quotes: usize) -> &str {
    if quotes == 0 {
        return leading;
    }
    let Some(at) = leading.rfind(ch::QUOTE) else {
        return leading;
    };
    let rest = &leading[at + 1..];
    grammar::after_quote(rest)
}

/// C2-W-022, C2-W-024, C2-W-059: `trim_line_edges`, except that a line inside a multiline braced comment drops only
/// the host indentation, so the canonical space before its closer stays.
fn normalize_authored_content(
    text: &str,
    kids: Arr<'_>,
    leaf: N<'_>,
    host: &AuthoredHost<'_>,
) -> String {
    if !text.contains(grammar::COMMENT_OPEN) || !text.contains('\n') {
        return trim_line_edges(text);
    }
    let continuation = braced_comment_continuation_lines(kids);
    if continuation.is_empty() {
        return trim_line_edges(text);
    }
    let first_line = kids
        .first()
        .and_then(|n| node::pos_field(n, "startLine"))
        .or_else(|| node::pos_field(leaf, "startLine"))
        .unwrap_or(1);
    let indent = host.content_indent();
    trim_lines(text, |at, line| {
        let source_line = first_line.saturating_add(i64::try_from(at).unwrap_or(i64::MAX));
        if !continuation.contains(&source_line) {
            return line.trim_start_matches([' ', '\t']);
        }
        let blanks = line.len() - line.trim_start_matches([' ', '\t']).len();
        line.get(blanks.min(indent)..).unwrap_or(line)
    })
}

/// The source lines after the first of each multiline braced comment below `nodes`.
fn braced_comment_continuation_lines(nodes: Arr<'_>) -> HashSet<i64> {
    let mut lines = HashSet::new();
    let mut pending: Vec<N<'_>> = nodes.iter().collect();
    while let Some(n) = pending.pop() {
        if kind(n) == NodeKind::Comment
            && node::s(n, "form") == Some("braced")
            && node::s(n, "value").is_some_and(|v| v.contains('\n'))
            && let (Some(start), Some(end)) = (
                node::pos_field(n, "startLine"),
                node::pos_field(n, "endLine"),
            )
        {
            lines.extend(start + 1..=end);
        }
        node::for_each_slot(n, false, &mut |slot, _, _| pending.extend(slot.iter()));
    }
    lines
}

/// C2-W-022, C2-W-024, C2-I-002: a line feed inside a node, as in a code span or a wrapped label, ends no line with
/// blanks and starts none with them; one blank stays behind an odd run of backslashes, the hard-break spelling.
pub(super) fn trim_line_edges(text: &str) -> String {
    trim_lines(text, |_, line| line.trim_start_matches([' ', '\t']))
}

/// Trims the blanks ending each line but the last as `trim_line_edges` does; `lead` cuts each later line's start.
fn trim_lines<'a>(text: &'a str, lead: impl Fn(usize, &'a str) -> &'a str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut lines = text.split('\n').enumerate().peekable();
    while let Some((at, mut line)) = lines.next() {
        if at > 0 {
            out.push('\n');
            line = lead(at, line);
        }
        if lines.peek().is_none() {
            out.push_str(line);
            break;
        }
        let core = line.trim_end_matches([' ', '\t']);
        out.push_str(core);
        let slashes = core.len() - core.trim_end_matches('\\').len();
        if core.len() < line.len() && slashes % 2 == 1 {
            out.push(' ');
        }
    }
    out
}

/// Adds a line break's authored spelling, including a terminal hard break with no LF (C2-W-079).
pub(super) fn append_authored_break(
    b: N<'_>,
    to: usize,
    at: &mut usize,
    prefixes: &mut LinePrefixes,
    text: &mut String,
    decode: &impl Fn(usize, usize) -> Option<String>,
) -> Option<()> {
    let (start, end) = span(b)?;
    if start < *at {
        return None;
    }
    let spelled = decode(start, end)?;
    if !spelled.contains('\n') && end != to {
        return None;
    }
    text.push_str(&prefixes.strip(&decode(*at, start)?));
    if let Some((head, next)) = spelled.split_once('\n') {
        text.push_str(head.trim_end_matches([' ', '\t', '\r']));
        text.push('\n');
        prefixes.prefix = next.to_string();
    } else {
        text.push_str(&spelled);
    }
    *at = end;
    Some(())
}

/// The soft and hard breaks below `nodes`, in document order.
pub(super) fn line_breaks<'t>(nodes: Arr<'t>) -> Vec<N<'t>> {
    let mut breaks = Vec::new();
    let mut pending: Vec<N<'t>> = nodes.iter().rev().collect();
    while let Some(n) = pending.pop() {
        if matches!(kind(n), NodeKind::SoftBreak | NodeKind::HardBreak) {
            breaks.push(n);
        }
        let mut below = Vec::new();
        node::for_each_slot(n, true, &mut |slot, _, _| below.extend(slot.iter()));
        pending.extend(below.into_iter().rev());
    }
    breaks
}

/// The authored line break `n`: its line up to the line end without blanks, the container prefix behind it, and its
/// byte range.
pub(super) fn break_parts(
    n: N<'_>,
    decode: &impl Fn(usize, usize) -> Option<String>,
) -> Option<(String, String, usize, usize)> {
    let (start, end) = span(n)?;
    let spelled = decode(start, end)?;
    let cut = spelled.find('\n')?;
    Some((
        spelled
            .get(..cut)?
            .trim_end_matches([' ', '\t', '\r'])
            .to_string(),
        spelled.get(cut + 1..)?.to_string(),
        start,
        end,
    ))
}

/// C2-W-016: a lone CR at the end of a written line has no spelling.
pub(super) fn ends_line_in_lone_cr(text: &str) -> bool {
    text.match_indices('\r').any(|(i, _)| {
        text.get(i + 1..)
            .unwrap_or_default()
            .trim_start_matches([' ', '\t'])
            .chars()
            .next()
            .is_none_or(|c| c == '\n')
    })
}

/// The container prefixes the authored lines of a leaf block drop: the prefix the last break node spelled behind its
/// line end, and the number of quote markers before the block's content on its first line.
pub(super) struct LinePrefixes {
    pub(super) prefix: String,
    pub(super) quotes: usize,
}

impl LinePrefixes {
    /// `text` with `prefix` taken off each line after the first that holds it. A line that does not, as one inside a
    /// node that holds no break node, drops up to `quotes` leading quote markers; a lazy line has none to drop.
    pub(super) fn strip(&self, text: &str) -> String {
        if (self.prefix.is_empty() && self.quotes == 0) || !text.contains('\n') {
            return text.to_string();
        }
        let mut out = String::with_capacity(text.len());
        for (at, line) in text.split('\n').enumerate() {
            if at == 0 {
                out.push_str(line);
                continue;
            }
            out.push('\n');
            match line
                .strip_prefix(self.prefix.as_str())
                .filter(|_| !self.prefix.is_empty())
            {
                Some(rest) => out.push_str(rest),
                None => out.push_str(without_quote_markers(line, self.quotes)),
            }
        }
        out
    }
}

/// The number of `>` bytes before byte `from` on its line, the quote markers an authored content line can carry.
fn quote_depth(source: &str, from: usize) -> usize {
    let head = source.as_bytes().get(..from).unwrap_or_default();
    let line = head.rsplit(|&b| b == b'\n').next().unwrap_or_default();
    line.iter()
        .fold(0, |n, &b| n + usize::from(b == byte::QUOTE))
}

/// `line` without up to `depth` leading quote markers, each with the blanks before it and one blank after it.
fn without_quote_markers(line: &str, depth: usize) -> &str {
    let mut rest = line;
    for _ in 0..depth {
        let Some(after) = rest.trim_start_matches([' ', '\t']).strip_prefix(ch::QUOTE) else {
            break;
        };
        rest = grammar::after_quote(after);
    }
    rest
}

/// The references of `group` whose sidecar records their verbatim text, in document order.
pub(super) fn verbatim_references<'t>(w: &Writer<'t>, group: Arr<'t>) -> Vec<N<'t>> {
    let mut references = Vec::new();
    let mut pending: Vec<N<'t>> = group.iter().collect();
    while let Some(n) = pending.pop() {
        if has(n, "key") && w.fact(n).is_some_and(|f| f.raw_ref.is_some()) {
            references.push(n);
        }
        node::for_each_slot(n, false, &mut |kids, _, _| pending.extend(kids.iter()));
    }
    references.sort_by_key(|&n| span(n).map_or(usize::MAX, |(s, _)| s));
    references
}

/// C2-B-085: the first definition of a term wins.
pub(super) fn read_abbreviations(doc: V<'_>) -> scope::Terms {
    let mut seen = HashSet::new();
    let mut terms = Vec::new();
    for c in children(doc) {
        if kind(c) != NodeKind::AbbreviationDef {
            continue;
        }
        let key = node::s(c, "key").unwrap_or("").to_string();
        if seen.insert(key.clone()) {
            terms.push((key, node::s(c, "expansion").unwrap_or("").to_string()));
        }
    }
    terms.sort_by(|a: &(String, String), b| a.0.cmp(&b.0));
    std::sync::Arc::new(terms)
}
