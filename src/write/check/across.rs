//! Partner closers and escapes for content that reads across a closer or an
//! opener.

use super::super::inline::{
    IN_BRACKET, IN_EMPHASIS, IN_NOTE, IN_STRONG, escape_offsets, write_enclosed, write_inlines,
};
use super::super::node::{N, children, has, id, is_break, outer_text, s, span, text};
use super::super::state::Writer;
use super::{
    Body, Built, Check, Chunk, Site, Takes, closing_mark, content_flags, escape_at,
    escape_run_opener, every_caret_counts, exhausted, has_opener_shape, holds_caret_pair,
    is_escaped, lose_value, probe_escapes, refs, text_at, written_texts_below,
};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::grammar::{self, byte, ch};
use crate::write::node::kind;

/// Each `]` of a bracketed content with the `[` of that content it closes.
pub type Partners<'t> = Vec<((N<'t>, usize), (N<'t>, usize))>;

/// The bracket partners in the content of each bracketed node below `nodes`.
pub fn partner_closers<'t>(nodes: &[N<'t>]) -> Partners<'t> {
    let mut partners = Vec::new();
    let mut pending: Vec<N<'t>> = nodes.to_vec();
    while let Some(node) = pending.pop() {
        if kind(node) == NodeKind::Text {
            continue;
        }
        if closing_mark(kind(node)) != Some(byte::RBRACKET) {
            let (title, caption) = outer_text(node);
            pending.extend(title.into_iter().flatten());
            pending.extend(caption);
            pending.extend(children(node).iter());
            continue;
        }
        let mut open: Vec<(N<'t>, usize)> = Vec::new();
        let mut content: Vec<N<'t>> = children(node).iter().collect();
        content.reverse();
        while let Some(n) = content.pop() {
            if closing_mark(kind(n)) == Some(byte::RBRACKET) {
                pending.push(n);
            } else if kind(n) == NodeKind::Text {
                for (at, &b) in text(n).as_bytes().iter().enumerate() {
                    match b {
                        byte::LBRACKET => open.push((n, at)),
                        byte::RBRACKET => {
                            if let Some(partner) = open.pop() {
                                partners.push(((n, at), partner));
                            }
                        }
                        _ => {}
                    }
                }
            } else if has(n, "children") {
                content.extend(children(n).iter().rev());
            }
        }
    }
    partners
}

/// C2-W-125 case five: a `[` escaped in the content of a bracketed node leaves
/// the `]` it paired with bare, which would end that node early; that `]` takes
/// its backslash in the same round.
pub fn escape_partner_closers<'t>(w: &Writer<'t>, c: &mut Check<'t>, partners: &Partners<'t>) {
    for &((n, at), (p, pat)) in partners {
        if is_escaped(w, c, p, pat) {
            escape_at(w, c, n, at);
        }
    }
}

pub(super) fn escape_content_construct<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
) -> bool {
    let kids = children(e);
    if !has(e, "children") || kids.is_empty() {
        return false;
    }
    let word = w.stand_in(e, "word", "x");
    let mut flat: Vec<N<'t>> = Vec::with_capacity(kids.len() + 1);
    flat.push(word);
    for n in kids {
        flat.push(if kind(n) == NodeKind::SoftBreak {
            w.stand_in(n, "space", " ")
        } else {
            n
        });
    }
    let mut with_word = vec![word];
    with_word.extend(kids.iter());
    let variants: Vec<Vec<N<'t>>> = if is_break(kids.first()) {
        vec![with_word, flat]
    } else {
        vec![refs(kids), with_word, flat]
    };
    let flags = content_flags(c, e);
    for expected in variants {
        if let Some(found) = probe_escapes(w, c, e, &expected, flags, Site::Content, &Takes::All) {
            return found;
        }
    }
    false
}

pub(super) const MAX_ACROSS: usize = 16;

pub(super) fn is_paired_mark(n: V<'_>) -> bool {
    (grammar::delimiter(kind(n)).is_some() || kind(n) == NodeKind::Link) && has(n, "children")
}

/// The terminal link of a nested chain has no markup that can expose another label opener.
pub(super) fn settled_terminal(link: V<'_>) -> bool {
    let kids = children(link);
    kids.iter().any(|k| kind(k) == NodeKind::Link)
        || (kids.len() == 1 && kids.first().is_some_and(|k| kind(k) == NodeKind::Text))
}

/// Whether bare text holds another construct opener or an unclosed bracket.
pub(super) fn text_can_cross(
    w: &Writer<'_>,
    node: V<'_>,
    flags: u32,
    brackets: &mut usize,
) -> bool {
    let escaped = escape_offsets(w, node, flags);
    let mut next = 0;
    for (at, &b) in text(node).as_bytes().iter().enumerate() {
        if escaped.get(next) == Some(&at) {
            next += 1;
            continue;
        }
        match b {
            byte::LBRACKET => *brackets += 1,
            byte::RBRACKET if *brackets > 0 => *brackets -= 1,
            _ if grammar::CROSSING.has(b) => return true,
            _ => {}
        }
    }
    false
}

/// A link bounds its own bracket pairs only if every nested label is settled as well.
pub(super) fn can_cross_link_closer(w: &Writer<'_>, kids: Arr<'_>, flags: u32) -> bool {
    let mut brackets = 0;
    let mut pending: Vec<(V<'_>, u32)> = kids.iter().rev().map(|n| (n, flags)).collect();
    while let Some((node, flags)) = pending.pop() {
        match kind(node) {
            NodeKind::Link => {
                if !settled_terminal(node)
                    || can_cross_link_closer(w, children(node), flags | IN_BRACKET)
                {
                    return true;
                }
            }
            NodeKind::Text => {
                if text_can_cross(w, node, flags, &mut brackets) {
                    return true;
                }
            }
            NodeKind::Strong | NodeKind::Emphasis => {
                let inside = flags
                    | if kind(node) == NodeKind::Strong {
                        IN_STRONG
                    } else {
                        IN_EMPHASIS
                    };
                pending.extend(children(node).iter().rev().map(|n| (n, inside)));
            }
            _ => return true,
        }
    }
    brackets != 0
}

pub(super) fn escape_across_closer<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    i: usize,
) -> bool {
    let Some(&e) = es.get(i) else { return false };
    // A span and a note close with a bracket as a link does (C2-W-088).
    let bracketed =
        matches!(kind(e), NodeKind::Span | NodeKind::InlineFootnote) && has(e, "children");
    if !(is_paired_mark(e) || bracketed)
        || !written_texts_below(e)
            .iter()
            .any(|t| grammar::CROSSING.find(text(t).as_bytes()).is_some())
    {
        return false;
    }
    let note = kind(e) == NodeKind::InlineFootnote;
    let flags = content_flags(c, e) | if note { IN_NOTE } else { 0 };
    let link = kind(e) == NodeKind::Link;
    if link && !can_cross_link_closer(w, children(e), flags) {
        return false;
    }
    let outer = c.flags;
    let spelled = write_inlines(w, &[e], outer);
    let content = write_enclosed(w, &refs(children(e)), flags);
    let tail = match kind(e) {
        NodeKind::Link | NodeKind::Span => spelled.len().saturating_sub(1 + content.len()),
        NodeKind::InlineFootnote => spelled.len().saturating_sub(2 + content.len()),
        _ => (spelled.len().saturating_sub(content.len())) / 2,
    };
    let closer_text = spelled
        .get(spelled.len().saturating_sub(tail)..)
        .unwrap_or("")
        .to_string();
    let closer = w.stand_in(e, "closer", &closer_text);
    let word = w.stand_in(e, "word", "x");
    let end = es.len().min(i + 1 + MAX_ACROSS);
    let mut inlines: Vec<N<'t>> = refs(children(e));
    inlines.push(closer);
    inlines.extend(es.get(i + 1..end).unwrap_or(&[]).iter().copied());
    let takes = Takes::Across {
        closer: id(closer),
        word: id(word),
        own: written_texts_below(e).into_iter().map(id).collect(),
        mark: closing_mark(kind(e)),
        note,
    };
    if probe_escapes(w, c, e, &inlines, flags, Site::Across, &takes) == Some(true) {
        return true;
    }
    let mut behind = vec![word];
    behind.extend(inlines);
    probe_escapes(w, c, e, &behind, flags, Site::Across, &takes) == Some(true)
}

pub(super) fn escape_content_line<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    i: usize,
) -> bool {
    let Some(&e) = es.get(i) else { return false };
    if c.inline_context.leaf == Some(NodeKind::Paragraph) {
        escape_paragraph_line(w, c, e)
    } else {
        escape_lines_inside(w, c, e, through_line_end(es, i), false)
    }
}

/// In a heading or a term, whose bare parse reports only the first line: the block of that line hides the openers behind
/// it. `whole` starts with the outermost node whose source ends with that of `e` and goes to the end of the line.
/// Returns `asked`, or true where a line inside `e` takes an escape.
fn escape_lines_inside<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    whole: &[N<'t>],
    mut asked: bool,
) -> bool {
    if !has(e, "children") {
        return asked;
    }
    let nodes = refs(children(e));
    for (at, &node) in nodes.iter().enumerate() {
        let line = through_line_end(&nodes, at);
        let ends = at + line.len() == nodes.len();
        asked = escape_lines_inside(w, c, node, if ends { whole } else { line }, asked);
        let from = at + 1;
        if !is_break(Some(node))
            || nodes.get(from).is_none_or(|n| kind(*n) != NodeKind::Text)
            || !has_opener_shape(&nodes, from)
        {
            continue;
        }
        // The parse reports the first line, so it opens a block, whatever the nodes around `e` put behind it.
        let opens = if asked {
            let line = through_line_end(&nodes, from);
            let ends = from + line.len() == nodes.len();
            ends_content(w, c, &nodes, from, if ends { whole } else { line })
        } else {
            interrupts_in_container(w, c, &nodes, from)
        };
        asked |= opens && escape_run_opener(w, c, &nodes, from);
    }
    asked
}

/// The nodes from `from` to the end of its line, with a hard break there, which writes a backslash.
fn through_line_end<'a, 't>(nodes: &'a [N<'t>], from: usize) -> &'a [N<'t>] {
    let rest = nodes.get(from..).unwrap_or(&[]);
    let len = rest.iter().skip(1).position(|n| is_break(Some(*n)));
    let len = len.map_or(rest.len(), |at| {
        let hard = rest
            .get(at + 1)
            .is_some_and(|n| kind(*n) == NodeKind::HardBreak);
        at + 1 + usize::from(hard)
    });
    rest.get(..len).unwrap_or(rest)
}

fn escape_paragraph_line<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, e: N<'t>) -> bool {
    if !has(e, "children") {
        return false;
    }
    let nodes = refs(children(e));
    let mut asked = false;
    for (at, &node) in nodes.iter().enumerate() {
        if !asked && has(node, "children") && escape_paragraph_line(w, c, node) {
            return true;
        }
        if !is_break(Some(node)) {
            continue;
        }
        let from = at + 1;
        let opens = nodes.get(from).is_some_and(|n| kind(*n) == NodeKind::Text)
            && has_opener_shape(&nodes, from)
            && if asked {
                interrupts(w, c, &nodes, from, "")
            } else {
                interrupts_in_container(w, c, &nodes, from)
            };
        asked |= opens && escape_run_opener(w, c, &nodes, from);
        // Behind a row or a heading the next line starts a block of its own, which the bare parse reports as well.
        let goes_on = c.inline_context.leaf == Some(NodeKind::Paragraph)
            && opens
            && ends_with_its_line(w, c, &nodes, from);
        if asked && !goes_on {
            return true;
        }
    }
    asked
}

/// C2-W-092: whether the line that starts at `nodes[from]`, as a later line of a paragraph, interrupts it.
pub(super) fn interrupts_paragraph<'t>(
    w: &mut Writer<'t>,
    c: &Check<'t>,
    nodes: &[N<'t>],
    from: usize,
) -> bool {
    interrupts(w, c, nodes, from, "x\n")
}

/// A paragraph in an item, up to the start of its second line.
const IN_ITEM: &str = "- x\n  ";

/// [`interrupts_paragraph`] in the container under comparison: at a content column a list marker interrupts too.
fn interrupts_in_container<'t>(
    w: &mut Writer<'t>,
    c: &Check<'t>,
    nodes: &[N<'t>],
    from: usize,
) -> bool {
    interrupts(w, c, nodes, from, before_line(c))
}

const fn before_line(c: &Check<'_>) -> &'static str {
    match c.body {
        Body::AtContentColumn => IN_ITEM,
        Body::AtMargin => "x\n",
    }
}

/// [`interrupts_in_container`] with all that stands behind the line where `whole` ends with it: a closer can keep the
/// line from opening a block, and a pipe behind the closer makes it a row.
fn ends_content<'t>(
    w: &mut Writer<'t>,
    c: &Check<'t>,
    nodes: &[N<'t>],
    from: usize,
    whole: &[N<'t>],
) -> bool {
    let mut line = first_written_line(w, c, nodes, from);
    let written = write_inlines(w, whole, c.flags);
    let last = written.trim_end_matches('\n').rsplit('\n').next();
    if let Some((_, behind)) = last.and_then(|last| last.split_once(&line)) {
        line += behind;
    }
    opens_behind(w, &line, before_line(c))
}

fn interrupts<'t>(
    w: &mut Writer<'t>,
    c: &Check<'t>,
    nodes: &[N<'t>],
    from: usize,
    before: &str,
) -> bool {
    let line = first_written_line(w, c, nodes, from);
    opens_behind(w, &line, before)
}

fn opens_behind(w: &mut Writer<'_>, line: &str, before: &str) -> bool {
    probe_line(w, before.to_owned() + line, before == IN_ITEM, |body| {
        body.single()
            .is_none_or(|only| kind(only) != NodeKind::Paragraph)
    })
}

/// Whether the block that the line at `nodes[from]` opens takes no text line behind it.
fn ends_with_its_line<'t>(w: &mut Writer<'t>, c: &Check<'t>, nodes: &[N<'t>], from: usize) -> bool {
    let line = first_written_line(w, c, nodes, from) + "\nx";
    probe_line(w, line, false, |body| body.single().is_none())
}

fn first_written_line<'t>(
    w: &mut Writer<'t>,
    c: &Check<'t>,
    nodes: &[N<'t>],
    from: usize,
) -> String {
    let mut end = from;
    while nodes.get(end).is_some_and(|n| !is_break(Some(*n))) {
        end += 1;
    }
    let written = write_inlines(w, nodes.get(from..end).unwrap_or(&[]), c.flags);
    // A node of the line may hold later lines, which are not the ones asked about.
    written.split('\n').next().unwrap_or("").to_owned()
}

/// What `test` says of the blocks `source` parses to, of those in its item with `in_item`.
fn probe_line(
    w: &mut Writer<'_>,
    source: String,
    in_item: bool,
    test: fn(Arr<'_>) -> bool,
) -> bool {
    if let Some(&known) = w.line_opens.get(&source) {
        return known;
    }
    if exhausted(w) {
        return false;
    }
    let chunk = Chunk::new(source.clone());
    let blocks = children(chunk.parse(w));
    let item = blocks.single().and_then(|list| children(list).single());
    let holds = test(item.filter(|_| in_item).map_or(blocks, children));
    w.line_opens.insert(source, holds);
    holds
}

pub(super) fn opener_shift(a: V<'_>) -> usize {
    match kind(a) {
        NodeKind::Image => grammar::IMAGE_OFFSET,
        NodeKind::LiteralInline => grammar::LITERAL_TEXT_SPAN_OFFSET,
        NodeKind::InlineFootnote => grammar::INLINE_FOOTNOTE_OFFSET,
        NodeKind::Math if super::super::node::flag(a, "display") => grammar::MATH_DISPLAY_OFFSET,
        NodeKind::Math => grammar::MATH_INLINE_OFFSET,
        NodeKind::SmartPunctuation => {
            let source = s(a, "source").unwrap_or("");
            if source.starts_with(grammar::BRACED_DASH) {
                grammar::BRACED_DASH_OFFSET
            } else if source.starts_with(ch::HYPHEN) {
                grammar::HYPHEN_OFFSET
            } else {
                0
            }
        }
        _ => 0,
    }
}

/// The first byte of the opener of `a`, where it is known.
pub(super) fn opener_byte(a: V<'_>) -> Option<u8> {
    match kind(a) {
        NodeKind::Image => Some(byte::IMAGE),
        NodeKind::Math => Some(byte::MATH),
        NodeKind::SmartPunctuation => s(a, "source").and_then(|x| x.bytes().next()),
        _ => None,
    }
}

pub(super) fn is_chain_opener(a: V<'_>) -> bool {
    // Footnote references always participate. Escaping a keyed link or
    // image changes the label, so the next bracket may no longer open it.
    let host = kind(a);
    host == NodeKind::FootnoteRef || (grammar::chain_opener(host) && !has(a, "key"))
}

pub(super) fn holds_closer(node: V<'_>) -> bool {
    if kind(node) == NodeKind::Image && s(node, "alt").is_some_and(|a| a.contains(ch::RBRACKET)) {
        return true;
    }
    children(node).iter().any(|c| {
        if kind(c) == NodeKind::Text {
            text(c).contains(ch::RBRACKET)
        } else {
            holds_closer(c)
        }
    })
}

/// The text node and offset `at` bytes into the run of text nodes starting at `es[i]`.
pub(super) fn run_offset<'t>(es: &[N<'t>], i: usize, mut at: usize) -> Option<(N<'t>, usize)> {
    let mut k = i;
    while let Some(n) = text_at(es, k) {
        let len = text(n).len();
        if at < len {
            return Some((n, at));
        }
        at -= len;
        k += 1;
    }
    None
}

/// C2-W-090, C2-W-099: each parsed dash unit takes its own second hyphen.
/// An earlier unit's escape does not move this opener back into its unit.
pub(super) fn dash_run_start(
    w: &Writer<'_>,
    c: &Check<'_>,
    e: N<'_>,
    start: usize,
    a: V<'_>,
) -> Option<usize> {
    if kind(a) != NodeKind::SmartPunctuation
        || !s(a, "source").is_some_and(|x| x.starts_with(ch::HYPHEN))
    {
        return Some(start);
    }
    (!is_escaped(w, c, e, start + grammar::HYPHEN_OFFSET)).then_some(start)
}

pub(super) fn escape_opener<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    e: N<'t>,
    es: &[N<'t>],
    i: usize,
    at: usize,
    a: V<'_>,
) {
    let b = text(e).as_bytes();
    let mut start = at;
    while matches!(b.get(start), Some(b' ' | b'\t')) {
        start += 1;
    }
    if kind(a) == NodeKind::InlineFootnote && escape_early_note_closer(w, c, es, i, start) {
        return;
    }
    let Some(start) = dash_run_start(w, c, e, start, a) else {
        return;
    };
    let shifted = start + opener_shift(a);
    // The opener's second character can sit in the next text node (C2-W-099).
    if shifted >= b.len()
        && b.get(start).copied() == opener_byte(a)
        && run_offset(es, i, shifted).is_some_and(|(n, k)| escape_at(w, c, n, k))
    {
        return;
    }
    // A probe may already have escaped the bracket. The sigil does not
    // independently open a construct in that case (C2-W-090).
    if c.rowless_trials.contains(&(id(e), shifted)) {
        return;
    }
    if escape_at(w, c, e, shifted) {
        let opener = b.get(shifted).copied();
        if (opener == Some(byte::LBRACKET) && is_chain_opener(a))
            || (opener == Some(byte::TICK) && grammar::ends_code_run(kind(a)))
        {
            c.chains.push((
                e,
                shifted,
                Built {
                    kind: kind(a),
                    start: span(a).map(|p| p.0),
                    holds_closer: holds_closer(a),
                },
            ));
        }
    } else if !escape_at(w, c, e, start + grammar::prefix_offset(a)) {
        lose_value(c, e, start);
    }
}

/// The index of the last node of `es` that holds a caret pair, found once per list to keep many notes linear.
fn last_caret_pair<'t>(w: &Writer<'t>, c: &mut Check<'t>, es: &[N<'t>]) -> Option<usize> {
    let key = (
        es.as_ptr() as usize,
        es.len(),
        es.first().map_or(0, |n| id(*n)),
    );
    match c.last_caret_pair {
        Some((known, last)) if known == key => last,
        _ => {
            let every = every_caret_counts(w, es.iter().copied());
            let last = es.iter().rposition(|n| holds_caret_pair(w, *n, every));
            c.last_caret_pair = Some((key, last));
            last
        }
    }
}

/// C2-W-125 case eight: a text `^[` whose span keeps a caret pair of the tree ordinary (C2-I-089) stays
/// bare, and the bare `]` that closed it early takes the backslash. Each round reaches the next such `]`.
pub(super) fn escape_early_note_closer<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    i: usize,
    start: usize,
) -> bool {
    let Some(&e) = es.get(i) else { return false };
    let b = text(e).as_bytes();
    // The `[` of the opener can start the next text node of a supplied tree.
    let split = start + 1 == b.len();
    let bracket = if split {
        es.get(i + 1)
            .filter(|n| kind(**n) == NodeKind::Text)
            .and_then(|n| text(*n).as_bytes().first().copied())
    } else {
        b.get(start + 1).copied()
    };
    if b.get(start) != Some(&byte::CARET)
        || bracket != Some(byte::LBRACKET)
        || last_caret_pair(w, c, es).is_none_or(|last| last <= i)
    {
        return false;
    }
    if c.notes_done.contains(&(id(e), start)) {
        return true;
    }
    let closer = if split {
        early_note_closer(w, c, es, i + 1, 1)
    } else {
        early_note_closer(w, c, es, i, start + 2)
    };
    if !closer.is_some_and(|(n, at)| escape_closer_of(w, c, n, at)) {
        return false;
    }
    c.early_closers += 1;
    later_note_closers(w, c, es, i, start + 2);
    true
}

pub(super) fn escape_closer_of<'t>(w: &Writer<'t>, c: &mut Check<'t>, n: N<'t>, at: usize) -> bool {
    if !escape_at(w, c, n, at) {
        return false;
    }
    c.closers.insert((id(n), at));
    true
}

/// C2-W-088: the round escapes for every note its parse reports, also those the comparison does not reach
/// behind a node that did not form, so each later text `^[` before a caret pair takes its early closer.
pub(super) fn later_note_closers<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    es: &[N<'t>],
    i: usize,
    from: usize,
) {
    let last = last_caret_pair(w, c, es).unwrap_or(0);
    for (k, &t) in es.iter().enumerate().take(last).skip(i) {
        if kind(t) != NodeKind::Text {
            continue;
        }
        let b = text(t).as_bytes();
        let mut at = if k == i { from } else { 0 };
        while at + 1 < b.len() {
            if b.get(at..at + 2) != Some(grammar::INLINE_NOTE.as_bytes()) {
                at += 1;
                continue;
            }
            if !is_escaped(w, c, t, at)
                && !is_escaped(w, c, t, at + 1)
                && early_note_closer(w, c, es, k, at + 2)
                    .is_some_and(|(n, p)| escape_closer_of(w, c, n, p))
            {
                c.notes_done.insert((id(t), at));
            }
            at += 2;
        }
    }
}

/// The bare `]` of the text from `es[i]` at `from` on that no bare `[` there pairs with. A node of the
/// tree between, as a strong, a code span or a link, holds no bracket of the note.
pub(super) fn early_note_closer<'t>(
    w: &Writer<'t>,
    c: &Check<'t>,
    es: &[N<'t>],
    i: usize,
    from: usize,
) -> Option<(N<'t>, usize)> {
    let mut depth = 0usize;
    for (k, &t) in es.iter().enumerate().skip(i) {
        if kind(t) != NodeKind::Text {
            continue;
        }
        let b = text(t).as_bytes();
        let start = if k == i { from } else { 0 };
        for (at, &ch) in b.iter().enumerate().skip(start) {
            if !grammar::is_bracket(ch) || is_escaped(w, c, t, at) {
                continue;
            }
            if ch == byte::LBRACKET {
                depth += 1;
            } else if depth == 0 {
                return Some((t, at));
            } else {
                depth -= 1;
            }
        }
    }
    None
}
