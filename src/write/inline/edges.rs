//! Delimiter flanking depends on the children that reach the source.

use super::{Arr, NodeKind, V, Writer, attrs, children, id, kind, lose, plain_block, s, text};
use crate::write::note_pairs::writes_fallback;

#[derive(Clone, Copy)]
enum Side {
    Start,
    End,
}

pub(in crate::write) fn text_suffix(node: V<'_>) -> bool {
    attrs(node).is_some() || s(node, "lang").is_some()
}

pub(in crate::write) fn invisible_text(node: V<'_>) -> bool {
    kind(node) == NodeKind::Text && text(node).is_empty() && !text_suffix(node)
}

/// These atoms write their field directly, without opening delimiters.
fn bare_text(node: V<'_>) -> Option<&str> {
    match kind(node) {
        NodeKind::Text => Some(text(node)),
        NodeKind::CitationGroup => Some(s(node, "raw").unwrap_or("")),
        NodeKind::Abbreviation => Some(s(node, "key").unwrap_or("")),
        _ => None,
    }
}

fn bare_suffix(node: V<'_>) -> bool {
    kind(node) != NodeKind::CitationGroup && text_suffix(node)
}

pub(in crate::write) fn empty_wrapper(node: V<'_>) -> bool {
    if kind(node) == NodeKind::Ruby {
        return crate::write::node::list(node, "pairs").is_none_or(Arr::is_empty);
    }
    holds_nothing(node)
}

/// C2-W-117: a pair whose content writes nothing. Its two delimiters alone would be text, so the pair is left out with
/// its attributes.
pub(in crate::write) fn holds_nothing(node: V<'_>) -> bool {
    super::grammar::delimiter(kind(node)).is_some() && children(node).iter().all(writes_nothing)
}

pub(in crate::write) fn writes_nothing(node: V<'_>) -> bool {
    match kind(node) {
        NodeKind::Text => text(node).is_empty(),
        NodeKind::SmallCaps => children(node).iter().all(writes_nothing),
        NodeKind::InlineExtension => {
            writes_fallback(node) && fallback(node).iter().all(writes_nothing)
        }
        _ => holds_nothing(node),
    }
}

/// The content that the writer writes for an extension without a readable source.
pub(in crate::write) fn fallback(node: V<'_>) -> Arr<'_> {
    crate::write::node::list(node, "fallback").unwrap_or_else(|| children(node))
}

/// C2-W-117: loses the pair `node`, which is left out, and the extensions it holds.
pub(in crate::write) fn lose_left_out(w: &mut Writer<'_>, node: V<'_>) {
    lose(w, node, None);
    lose_extensions_below(w, node, false);
}

/// Loses the extensions below `node`, and in a fallback each node but the texts.
pub(in crate::write) fn lose_extensions_below(w: &mut Writer<'_>, node: V<'_>, in_fallback: bool) {
    let content = if kind(node) == NodeKind::InlineExtension {
        fallback(node)
    } else {
        children(node)
    };
    for child in content {
        let is_extension = kind(child) == NodeKind::InlineExtension;
        if is_extension || (in_fallback && kind(child) != NodeKind::Text) {
            lose(w, child, None);
        }
        let in_fallback = is_extension || (in_fallback && kind(child) == NodeKind::SmallCaps);
        lose_extensions_below(w, child, in_fallback);
    }
}

/// The inline source form of an extension, or `None` where it has none.
pub(in crate::write) fn source_form(node: V<'_>) -> Option<String> {
    let source = node
        .get("source")
        .filter(|src| s(*src, "form") == Some("inline"))?;
    let part = |field| s(source, field).unwrap_or("");
    Some(format!(":{}[{}]", part("name"), part("body")))
}

/// `form` as it is written. C2-W-098: in a cell each pipe outside a code span takes a backslash.
pub(in crate::write) fn placed_form(form: String, in_cell: bool) -> String {
    if !in_cell || !form.contains('|') {
        return form;
    }
    let mut out = String::with_capacity(form.len() + 1);
    let mut rest = form.as_str();
    while let Some(first) = rest.chars().next() {
        let part = match first {
            '\\' => first.len_utf8() + rest.chars().nth(1).map_or(0, char::len_utf8),
            '`' => {
                let run = rest.len() - rest.trim_start_matches('`').len();
                code_end(rest, run).unwrap_or(run)
            }
            _ => first.len_utf8(),
        };
        if first == '|' {
            out.push('\\');
        }
        let (written, behind) = rest.split_at(part);
        out.push_str(written);
        rest = behind;
    }
    out
}

/// The end of the code span that the first `run` backticks of `text` open.
fn code_end(text: &str, run: usize) -> Option<usize> {
    let mut at = run;
    while let Some(found) = text.get(at..)?.find('`') {
        let start = at + found;
        let behind = text.get(start..)?;
        let len = behind.len() - behind.trim_start_matches('`').len();
        at = start + len;
        if len == run {
            return Some(at);
        }
    }
    None
}

/// The offset behind the code span that the backticks at `at` open, or behind those backticks where they open none.
pub(in crate::write) fn code_behind(text: &str, at: usize) -> usize {
    let rest = text.get(at..).unwrap_or_default();
    let run = rest.len() - rest.trim_start_matches('`').len();
    at + code_end(rest, run).unwrap_or(run)
}

/// C2-X-023: flanking may ask about an extension before it is written.
/// Charge its readback once, and leave loss reporting to the actual write.
pub(super) fn inline_source(w: &mut Writer<'_>, node: V<'_>) -> Option<String> {
    if w.sources.is_closed(node) {
        return None;
    }
    let form = source_form(node)?;
    let accepted = if let Some(&known) = w.sources.readable.get(&id(node)) {
        known
    } else {
        let chunk = crate::write::check::Chunk::new(format!("{form}{}\n", plain_block(node)));
        let same = children(chunk.parse(w)).single().is_some_and(|p| {
            kind(p) == NodeKind::Paragraph
                && children(p)
                    .single()
                    .is_some_and(|x| crate::write::extension::may_read_back(w, node, x))
        });
        w.sources.readable.insert(id(node), same);
        same
    };
    accepted.then_some(form)
}

/// C2-X-023: the content of an extension that no source form spells.
pub(super) fn written_fallback<'a>(w: &mut Writer<'_>, node: V<'a>) -> Option<Arr<'a>> {
    (s(node, "name").is_some_and(|name| name.contains('.')) && inline_source(w, node).is_none())
        .then(|| fallback(node))
}

/// The raw spelling of a citation group that forms no bracket pair of its own.
pub(super) fn raw_text(node: V<'_>) -> Option<&str> {
    s(node, "raw").filter(|raw| !raw.starts_with('['))
}

struct InlineEdges<'a, 't> {
    writer: &'a mut Writer<'t>,
    /// C2-I-026: whether a braced comment counts as nothing.
    past_comments: bool,
}

impl InlineEdges<'_, '_> {
    fn content<'a>(&mut self, node: V<'a>) -> Option<Arr<'a>> {
        match kind(node) {
            NodeKind::SmallCaps => Some(children(node)),
            // The first base precedes the opening parenthesis of the
            // annotation. Later pairs cannot affect either outer edge.
            NodeKind::Ruby => crate::write::node::list(node, "pairs")
                .and_then(Arr::first)
                .and_then(|pair| crate::write::node::list(pair, "base")),
            NodeKind::InlineExtension => written_fallback(self.writer, node),
            _ => None,
        }
    }

    /// The nodes of `nodes` that are written, without their transparent wrappers.
    fn leaves<'a>(&mut self, nodes: Arr<'a>, out: &mut Vec<V<'a>>) {
        for (i, node) in nodes.iter().enumerate() {
            match self.content(node) {
                Some(items) if !has_suffix(node) => self.leaves(items, out),
                _ if invisible_at(node, nodes.get(i + 1)) => {}
                _ => out.push(node),
            }
        }
    }

    fn end_before(&mut self, nodes: Arr<'_>, index: usize) -> Option<char> {
        for at in (0..index).rev() {
            let node = nodes.get(at)?;
            if invisible_at(node, nodes.get(at + 1)) || (self.past_comments && braced_comment(node))
            {
                continue;
            }
            let Some(items) = self.content(node) else {
                return last_char(node);
            };
            if has_suffix(node) {
                return Some(')');
            }
            if let Some(last) = self.end_before(items, items.len()) {
                return Some(last);
            }
        }
        None
    }

    fn first_content<'a>(&mut self, nodes: Arr<'a>) -> Option<V<'a>> {
        self.edge(nodes, Side::Start)
    }

    /// An empty wrapper leaves its neighbor at the edge. A suffix follows
    /// the fallback, so only its closing edge is necessarily the suffix.
    fn edge<'a>(&mut self, nodes: Arr<'a>, side: Side) -> Option<V<'a>> {
        for index in 0..nodes.len() {
            let at = match side {
                Side::Start => index,
                Side::End => nodes.len() - 1 - index,
            };
            let node = nodes.get(at)?;
            if invisible_at(node, nodes.get(at + 1)) || (self.past_comments && braced_comment(node))
            {
                continue;
            }
            let Some(items) = self.content(node) else {
                return Some(node);
            };
            let suffix = has_suffix(node);
            if suffix && matches!(side, Side::End) {
                return Some(node);
            }
            if let Some(inner) = self.edge(items, side) {
                return Some(inner);
            }
            if suffix {
                return Some(node);
            }
        }
        None
    }
}

/// A pair written at the edge of a transparent wrapper sees the
/// neighbors outside that wrapper as well as its own siblings.
pub(super) fn flank_wrapper(
    w: &mut Writer<'_>,
    node: V<'_>,
    (before, seen): (Option<char>, Option<char>),
    rest: &[V<'_>],
) {
    let mut edges = InlineEdges {
        writer: w,
        past_comments: false,
    };
    let Some(content) = edges.content(node) else {
        return;
    };
    let first = before.and_then(|_| edges.first_content(content));
    let last = if rest.is_empty() || has_suffix(node) {
        None
    } else {
        edges.edge(content, Side::End)
    };
    if let Some(first) = first
        && let Some(mark) = super::grammar::bare_mark(kind(first))
    {
        // The outer writer sees a wrapper, so its post-write glue check
        // cannot brace this exposed opener (C2-W-069).
        if before == Some(mark) && w.form(first) == 0 {
            w.glued.insert(super::id(first));
            w.brace(first);
        } else {
            super::mark_form(w, first, mark, None, before);
            // C2-I-026: a braced comment before the wrapper counts as nothing.
            if seen != before {
                super::mark_form(w, first, mark, None, seen);
            }
        }
    }
    if let Some(last) = last
        && let Some(mark) = super::grammar::bare_mark(kind(last))
    {
        let after = following(w, rest);
        super::mark_form(w, last, mark, after, None);
    }
}

/// What `nodes` give first, also through transparent wrappers.
pub(super) enum Ahead<'a> {
    Node(V<'a>),
    /// The parenthesis of a ruby without a base.
    Mark,
    /// They write nothing.
    End,
}

pub(super) fn ahead<'a>(w: &mut Writer<'_>, nodes: &[V<'a>]) -> Ahead<'a> {
    let mut edges = InlineEdges {
        writer: w,
        past_comments: false,
    };
    for (i, &node) in nodes.iter().enumerate() {
        if invisible_at(node, nodes.get(i + 1).copied()) {
            continue;
        }
        let Some(content) = edges.content(node) else {
            return Ahead::Node(node);
        };
        match edges.first_content(content) {
            Some(child) => return Ahead::Node(child),
            None if has_suffix(node) => return Ahead::Mark,
            None => {}
        }
    }
    Ahead::End
}

/// The first visible character after the closer, including a bare atom
/// exposed by a transparent wrapper. A suffix ends the search.
pub(super) fn following(w: &mut Writer<'_>, nodes: &[V<'_>]) -> Option<char> {
    match ahead(w, nodes) {
        Ahead::Node(node) => bare_text(node)?.chars().next(),
        Ahead::Mark | Ahead::End => None,
    }
}

/// Whether a no-break space can end the last line of the transparent wrapper `node`: its content ends in one, in a text of
/// a CR or in a soft break, which can both stand behind one.
pub(super) fn ends_in_space(w: &mut Writer<'_>, node: V<'_>) -> bool {
    let mut edges = InlineEdges {
        writer: w,
        past_comments: false,
    };
    let last = edges
        .content(node)
        .and_then(|content| edges.edge(content, Side::End));
    last.is_some_and(|last| match kind(last) {
        NodeKind::NonBreakingSpace | NodeKind::SoftBreak => true,
        NodeKind::Text => text(last).ends_with('\r'),
        _ => false,
    })
}

/// The last character written before `nodes[index]`, also through transparent wrappers. C2-I-026: a braced comment counts
/// as nothing. `None` at the start of `nodes`.
pub(super) fn written_before(w: &mut Writer<'_>, nodes: Arr<'_>, index: usize) -> Option<char> {
    let mut edges = InlineEdges {
        writer: w,
        past_comments: true,
    };
    edges.end_before(nodes, index)
}

/// The last character of a leaf or a pair. All markup ends in punctuation, which flanks alike.
fn last_char(node: V<'_>) -> Option<char> {
    match kind(node) {
        NodeKind::SoftBreak | NodeKind::HardBreak => Some('\n'),
        NodeKind::NonBreakingSpace => Some(' '),
        NodeKind::SmartPunctuation => crate::write::smart::source(node).chars().next_back(),
        NodeKind::Mention => s(node, "target")?.chars().next_back(),
        NodeKind::Tag => s(node, "name")?.chars().next_back(),
        NodeKind::Emphasis => Some(super::ch::EMPHASIS),
        NodeKind::Strong => Some(super::ch::STRONG),
        _ => match bare_text(node).filter(|_| !bare_suffix(node)) {
            Some(value) => value.chars().next_back(),
            None => Some(']'),
        },
    }
}

pub(super) fn braced_comment(node: V<'_>) -> bool {
    kind(node) == NodeKind::Comment && crate::write::node::s(node, "form") == Some("braced")
}

/// What the source of a braced comment gives as text: all behind the first closer in its value, without the comments
/// there (C2-W-059). `None` for another node.
pub(super) fn behind_comment(node: V<'_>) -> Option<String> {
    const OPEN: &str = "{%";
    const CLOSE: &str = "%}";
    if !braced_comment(node) {
        return None;
    }
    let value = crate::write::node::s(node, "value").unwrap_or_default();
    let Some((_, behind)) = value.split_once(CLOSE) else {
        return Some(String::new());
    };
    let behind = format!("{behind} {CLOSE}");
    let (mut text, mut rest) = (String::new(), behind.as_str());
    while let Some((before, comment)) = rest.split_once(OPEN)
        && let Some((_, after)) = comment.split_once(CLOSE)
    {
        text.push_str(before);
        rest = after;
    }
    text.push_str(rest);
    Some(text)
}

/// `nodes` behind the braced comments they start with. A comment that leaves text stays.
pub(super) fn past_comments<'a, 'v>(nodes: &'a [V<'v>]) -> &'a [V<'v>] {
    let comments = nodes
        .iter()
        .take_while(|node| behind_comment(**node).is_some_and(|text| text.is_empty()))
        .count();
    nodes.get(comments..).unwrap_or_default()
}

fn invisible_at(node: V<'_>, next: Option<V<'_>>) -> bool {
    if empty_wrapper(node) {
        return true;
    }
    let Some(value) = bare_text(node).filter(|_| !bare_suffix(node)) else {
        return false;
    };
    // write_part_into trims a text before a soft break in every inline list.
    value.is_empty()
        || (kind(node) == NodeKind::Text
            && crate::write::node::is(next, NodeKind::SoftBreak)
            && super::trim_end(value).is_empty())
}

/// Whether a transparent wrapper writes text behind its content. An extension writes its fallback alone.
fn has_suffix(node: V<'_>) -> bool {
    kind(node) == NodeKind::Ruby
}

fn opening_space(value: &str) -> bool {
    value
        .chars()
        .next()
        .is_some_and(|ch| crate::chars::is_flank_space(ch) || crate::chars::is_joining(ch))
}

fn closing_space(value: &str) -> bool {
    value
        .chars()
        .next_back()
        .is_some_and(crate::chars::is_flank_space)
}

/// With one text child and no matching delimiter, only flanking can
/// require braces. No child list, nesting cache or wrapper walk is needed.
pub(super) fn plain_pair(node: V<'_>, mark: char) -> Option<bool> {
    let child = children(node)
        .single()
        .filter(|n| kind(*n) == NodeKind::Text)?;
    let value = text(child);
    if value.contains(mark) {
        return None;
    }
    Some(opening_space(value) || (closing_space(value) && !bare_suffix(child)))
}

/// C2-I-047: whether a comment at the start of `nodes` ends at a closer in its value and leaves a space behind it.
fn comment_leaves_space(nodes: Arr<'_>) -> bool {
    nodes
        .iter()
        .map_while(behind_comment)
        .find(|text| !text.is_empty())
        .is_some_and(|text| opening_space(&text))
}

/// C2-W-069 (carve#6469): a matching mark can join either delimiter.
/// The same visible edges determine flanking under C2-I-047 and C2-I-048.
pub(super) fn needs_braces(w: &mut Writer<'_>, node: V<'_>, mark: char) -> bool {
    let mut edges = InlineEdges {
        writer: w,
        past_comments: true,
    };
    let nodes = children(node);
    if comment_leaves_space(nodes) {
        return true;
    }
    edges.first_content(nodes).is_some_and(|n| {
        matches!(kind(n), NodeKind::SoftBreak | NodeKind::NonBreakingSpace)
            // A break that no row can start behind is written as an escaped space.
            || edges.writer.sources.held_breaks.contains(&id(n))
            || bare_text(n).is_some_and(|v| opening_space(v) || v.starts_with(mark))
    }) || edges.edge(nodes, Side::End).is_some_and(|n| {
        matches!(
            kind(n),
            NodeKind::SoftBreak | NodeKind::HardBreak | NodeKind::NonBreakingSpace
        ) || bare_text(n).is_some_and(|v| {
            if bare_suffix(n) {
                return nodes.last().is_some_and(|last| id(last) == id(n))
                    && (ends_with_mark(v, mark) || (closing_space(v) && padded_mark(nodes, mark)))
                    && !closes_early(&mut edges, nodes, mark);
            }
            closing_space(v) || ends_with_mark(v, mark)
        })
    })
}

/// The last text ends in padding before its suffix. A mark in any text needs
/// braces, since a repair may escape one mark and leave the next to close the
/// pair. The marks beside a brace in a lone text get no escape.
fn padded_mark(nodes: Arr<'_>, mark: char) -> bool {
    let lone = nodes.len() == 1;
    nodes.iter().any(|node| {
        bare_text(node)
            .filter(|v| v.contains(mark))
            .is_some_and(|v| !lone || lone_mark_closes(v, mark))
    })
}

/// The run of marks at the end of the visible spelling scanned so far.
#[derive(Clone, Copy, Default)]
struct MarkRun {
    len: usize,
    /// A literal `{` stands before the run, in this text or an earlier one.
    brace: Option<usize>,
    /// The run holds a mark of a raw spelling, which no repair can escape.
    raw: bool,
}

impl MarkRun {
    fn push(&mut self, ch: char, mark: char, raw: bool, leaf: usize) {
        if ch == mark {
            self.len += 1;
            self.raw |= raw;
        } else {
            *self = Self {
                brace: (ch == super::ch::LBRACE).then_some(leaf),
                ..Self::default()
            };
        }
    }

    /// Whether a `}` behind the run closes a braced pair. A repair escapes a
    /// single mark, but behind a brace only one that stands whole in the last text.
    fn closes(self, last: usize) -> bool {
        self.raw || self.len > 1 || (self.len == 1 && self.brace.is_some_and(|leaf| leaf < last))
    }
}

/// Whether the joined spelling of `nodes` closes a braced pair before its end,
/// or ends in marks behind a literal `{`, which close no bare pair.
fn closes_early(edges: &mut InlineEdges<'_, '_>, nodes: Arr<'_>, mark: char) -> bool {
    let mut leaves = Vec::new();
    edges.leaves(nodes, &mut leaves);
    let last = leaves.len().saturating_sub(1);
    let mut run = MarkRun::default();
    for (i, &node) in leaves.iter().enumerate() {
        let Some(value) = bare_text(node) else {
            run = MarkRun::default();
            continue;
        };
        let raw = kind(node) != NodeKind::Text;
        // C2-I-055: a braced pair inside a raw value takes the first closer behind it.
        let mut inner = false;
        let mut before = None;
        for ch in value.chars() {
            if raw && ch == mark && before == Some(super::ch::LBRACE) {
                inner = true;
                run = MarkRun::default();
            } else if ch == super::ch::RBRACE && run.closes(last) {
                if !inner {
                    return true;
                }
                inner = false;
                run = MarkRun::default();
            } else {
                run.push(ch, mark, raw, i);
            }
            before = Some(ch);
        }
        if i < last && bare_suffix(node) {
            run = MarkRun::default();
        }
    }
    run.len > 0 && run.brace.is_some()
}

fn lone_mark_closes(value: &str, mark: char) -> bool {
    value.rsplit_once(mark).is_some_and(|(before, behind)| {
        !behind.starts_with(super::ch::RBRACE)
            && before.split(mark).any(|v| !v.ends_with(super::ch::LBRACE))
    })
}

/// C2-I-048: the mark closes the pair before a brace, so a suffix does not
/// shield it. Directly behind a literal `{` it is a braced opener (C2-I-055), which joins no run.
fn ends_with_mark(value: &str, mark: char) -> bool {
    value
        .strip_suffix(mark)
        .is_some_and(|before| !before.ends_with(super::ch::LBRACE))
}
