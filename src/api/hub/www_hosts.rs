//! comrak 1.2 links a bare `www.` only when its host holds a dot; GitHub and
//! micromark also link a one-label host such as `www.foo`. This links those
//! spans, with comrak's start and trailing-punctuation rules.

use super::enclosing::enclosing;
use comrak::nodes::{Ast, AstNode, NodeLink, NodeValue, Sourcepos};
use finl_unicode::categories::CharacterCategories;
use std::collections::HashMap;

pub(super) fn link<'a>(arena: &'a comrak::Arena<'a>, root: &'a AstNode<'a>, read: &str) {
    if !read.as_bytes().windows(4).any(is_www) {
        return;
    }
    let starts: Vec<usize> = std::iter::once(0)
        .chain(read.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    promote_emphasis(arena, root, read, &starts);
    let mut scan = WwwScan {
        arena,
        read,
        starts,
        brackets: HashMap::new(),
    };
    for node in candidate_nodes(root) {
        scan.link_node(node);
    }
}

fn candidate_nodes<'a>(root: &'a AstNode<'a>) -> Vec<&'a AstNode<'a>> {
    let media = |n: &'a AstNode<'a>| {
        matches!(
            n.data.borrow().value,
            NodeValue::Link(_) | NodeValue::Image(_)
        )
    };
    enclosing(root, media)
        .filter(|(node, media)| {
            media.is_none()
                && matches!(&node.data.borrow().value, NodeValue::Text(t) if t.as_bytes().windows(4).any(is_www))
        })
        .map(|(node, _)| node)
        .collect()
}

struct WwwScan<'a, 'r> {
    arena: &'a comrak::Arena<'a>,
    read: &'r str,
    starts: Vec<usize>,
    brackets: HashMap<*const AstNode<'a>, Brackets>,
}

impl<'a> WwwScan<'a, '_> {
    fn link_node(&mut self, node: &'a AstNode<'a>) {
        let (text, pos) = {
            let data = node.data.borrow();
            let NodeValue::Text(text) = &data.value else {
                return;
            };
            (text.to_string(), data.sourcepos)
        };
        if pos.start.line != pos.end.line {
            return;
        }
        let Some((start, end)) = offsets(pos, &self.starts) else {
            return;
        };
        let Some(raw) = self.read.get(start..end) else {
            return;
        };
        if raw != text && !raw.contains('\\') && !raw.contains('&') {
            return;
        }
        let context = inline_context(node);
        if let Some(context) = context {
            let key = std::ptr::from_ref(context);
            if let std::collections::hash_map::Entry::Vacant(entry) = self.brackets.entry(key)
                && let Some(state) = Brackets::new(context, self.read, &self.starts)
            {
                entry.insert(state);
            }
        }
        let state = context.and_then(|context| self.brackets.get(&std::ptr::from_ref(context)));
        let trimmed_context = context.is_some_and(|context| {
            matches!(
                context.data.borrow().value,
                NodeValue::Heading(_) | NodeValue::TableCell
            )
        });
        let spans = spans(
            self.read,
            state,
            start,
            raw.len(),
            ends_block(node),
            trimmed_context,
        );
        if !spans.is_empty() {
            let escaped_prefix = self.read[..start]
                .bytes()
                .rev()
                .take_while(|&b| b == b'\\')
                .count()
                % 2
                == 1;
            split(self.arena, node, raw, pos, &spans, escaped_prefix);
        }
    }
}

/// A GFM www literal consumes the opening emphasis marker and its text before
/// comrak can pair the marker with its closer. Leave that closer as text.
fn promote_emphasis<'a>(
    arena: &'a comrak::Arena<'a>,
    root: &'a AstNode<'a>,
    read: &str,
    starts: &[usize],
) {
    for node in candidate_nodes(root) {
        promote_emphasis_node(arena, node, read, starts);
    }
}

fn promote_emphasis_node<'a>(
    arena: &'a comrak::Arena<'a>,
    node: &'a AstNode<'a>,
    read: &str,
    starts: &[usize],
) {
    let Some(next) = node.next_sibling() else {
        return;
    };
    if !matches!(next.data.borrow().value, NodeValue::Emph(_)) {
        return;
    }
    let first = node.data.borrow().sourcepos;
    let emph = next.data.borrow().sourcepos;
    if first.end.line != emph.start.line || first.end.column + 1 != emph.start.column {
        return;
    }
    let Some((from, to)) = offsets(emph, starts) else {
        return;
    };
    let Some(raw) = read
        .get(from..to)
        .filter(|raw| raw.starts_with('*') && raw.ends_with('*'))
    else {
        return;
    };
    if !emphasis_link_consumes_open(read, starts, first, to) {
        return;
    }
    if next.children().count() != 1
        || !next
            .first_child()
            .is_some_and(|n| matches!(n.data.borrow().value, NodeValue::Text(_)))
    {
        return;
    }
    let mut data = node.data.borrow_mut();
    let NodeValue::Text(text) = &mut data.value else {
        return;
    };
    text.to_mut().push_str(&raw[..raw.len() - 1]);
    data.sourcepos = Sourcepos::from((
        first.start.line,
        first.start.column,
        emph.end.line,
        emph.end.column - 1,
    ));
    drop(data);
    let tail = emphasis_tail(arena, emph);
    next.insert_after(tail);
    next.detach();
}

fn emphasis_tail<'a>(arena: &'a comrak::Arena<'a>, emph: Sourcepos) -> &'a AstNode<'a> {
    arena.alloc(
        Ast::new_with_sourcepos(
            NodeValue::Text("*".into()),
            Sourcepos::from((
                emph.end.line,
                emph.end.column,
                emph.end.line,
                emph.end.column,
            )),
        )
        .into(),
    )
}

fn emphasis_link_consumes_open(read: &str, starts: &[usize], first: Sourcepos, to: usize) -> bool {
    let Some((start, _)) = offsets(first, starts) else {
        return false;
    };
    let consumed = to.saturating_sub(start + 1);
    spans(read, None, start, consumed, false, false)
        .iter()
        .any(|&(_, end)| end == consumed)
}

fn offsets(pos: Sourcepos, starts: &[usize]) -> Option<(usize, usize)> {
    let start = starts
        .get(pos.start.line.checked_sub(1)?)?
        .checked_add(pos.start.column.checked_sub(1)?)?;
    let end = starts
        .get(pos.end.line.checked_sub(1)?)?
        .checked_add(pos.end.column)?;
    Some((start, end))
}

/// The inline container whose bracket state precedes this text node.
fn inline_context<'a>(node: &'a AstNode<'a>) -> Option<&'a AstNode<'a>> {
    let mut at = node.parent();
    while let Some(parent) = at {
        if matches!(
            parent.data.borrow().value,
            NodeValue::Paragraph | NodeValue::Heading(_) | NodeValue::TableCell
        ) {
            return Some(parent);
        }
        at = parent.parent();
    }
    None
}

/// Bracket depth before each byte of a paragraph, heading or table cell.
struct Brackets {
    start: usize,
    open: Vec<bool>,
}

impl Brackets {
    fn new<'a>(container: &'a AstNode<'a>, read: &str, starts: &[usize]) -> Option<Self> {
        let pos = container.data.borrow().sourcepos;
        let start = starts.get(pos.start.line.checked_sub(1)?)? + pos.start.column - 1;
        let end = starts.get(pos.end.line.checked_sub(1)?)? + pos.end.column;
        let raw = read.get(start..end)?;
        let mut masked = vec![false; raw.len()];
        for node in container.descendants().skip(1) {
            if !matches!(
                node.data.borrow().value,
                NodeValue::Code(_)
                    | NodeValue::HtmlInline(_)
                    | NodeValue::Link(_)
                    | NodeValue::Image(_)
            ) {
                continue;
            }
            let pos = node.data.borrow().sourcepos;
            let Some((from, to)) = offsets(pos, starts) else {
                continue;
            };
            if let Some(slice) =
                masked.get_mut(from.saturating_sub(start)..to.saturating_sub(start))
            {
                slice.fill(true);
            }
        }
        let mut open = Vec::with_capacity(raw.len() + 1);
        open.push(false);
        let mut depth = 0usize;
        let mut escaped = false;
        for (&byte, &skip) in raw.as_bytes().iter().zip(&masked) {
            depth = match (byte, skip, escaped) {
                (b'[', false, false) => depth + 1,
                (b']', false, false) => depth.saturating_sub(1),
                _ => depth,
            };
            open.push(depth > 0);
            escaped = !skip && byte == b'\\' && !escaped;
        }
        Some(Self { start, open })
    }

    fn open(&self, at: usize) -> bool {
        at.checked_sub(self.start)
            .and_then(|offset| self.open.get(offset))
            .copied()
            .unwrap_or(false)
    }
}

/// Whether no inline follows `node` in its block.
fn ends_block(node: &AstNode<'_>) -> bool {
    let mut at = node;
    loop {
        if at.next_sibling().is_some() {
            return false;
        }
        match at.parent() {
            Some(parent) if !parent.data.borrow().value.block() => at = parent,
            _ => return true,
        }
    }
}

/// The `(from, to)` text offsets of each one-label `www.` link in the node
/// whose source is `read[start..start + len]`. micromark also takes `www`
/// alone as the domain where no label follows, short of the block's end.
fn spans(
    read: &str,
    brackets: Option<&Brackets>,
    start: usize,
    len: usize,
    last: bool,
    trimmed_context: bool,
) -> Vec<(usize, usize)> {
    let node = Node {
        read,
        brackets,
        start,
        len,
        last,
        trimmed_context,
    };
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = read
        .get(start + from..start + len)
        .and_then(|t| t.as_bytes().windows(4).position(is_www))
    {
        let i = from + at;
        from = i + 4;
        if let Some(end) = node.span_end(i) {
            found.push((i, end - start));
            from = end - start;
        }
    }
    found
}

fn is_www(bytes: &[u8]) -> bool {
    bytes.eq_ignore_ascii_case(b"www.")
}

/// A text node whose source is `read[start..start + len]`; `last` when no
/// inline follows it in its block.
struct Node<'r> {
    read: &'r str,
    brackets: Option<&'r Brackets>,
    start: usize,
    len: usize,
    last: bool,
    trimmed_context: bool,
}

impl Node<'_> {
    /// The source end of the link a `www.` at text offset `i` opens.
    fn span_end(&self, i: usize) -> Option<usize> {
        let (read, at) = (self.read, self.start + i);
        let before = at
            .checked_sub(1)
            .and_then(|b| read.as_bytes().get(b).copied());
        if before.is_some_and(|b| !b.is_ascii_whitespace() && !b"*_~([".contains(&b))
            || self.brackets.is_some_and(|brackets| brackets.open(at))
        {
            return None;
        }
        let host_start = at + 4;
        let (raw_host, second_label) = host(read.get(host_start..)?);
        let host = if raw_host.bytes().any(|byte| byte != b'_') {
            raw_host.trim_end_matches('_')
        } else {
            raw_host
        };
        let bare = self.bare(host, host_start)?;
        if invalid_host(read, at, host_start, raw_host, host, second_label, bare) {
            return None;
        }
        let extent = read[at..]
            .find(|c: char| c.is_ascii_whitespace())
            .map_or(read.len(), |e| at + e);
        let mut end = trim(&read[at..extent]) + at;
        // micromark trails a `]` off a path that follows no host.
        while bare && read[..end].ends_with(']') {
            end = trim(&read[at..end - 1]) + at;
        }
        let floor = if bare {
            host_start - 1
        } else {
            host_start + host.len()
        };
        (floor..=self.start + self.len)
            .contains(&end)
            .then_some(end)
    }

    /// Whether a host of `_` alone, which micromark trails off, leaves `www`
    /// as the domain; `None` where micromark links nothing. It refuses an
    /// empty host only where the block ends right after `www.`.
    fn bare(&self, host: &str, host_start: usize) -> Option<bool> {
        if host.is_empty()
            && self.read.as_bytes().get(host_start) == Some(&b'\\')
            && self
                .read
                .as_bytes()
                .get(host_start + 1)
                .is_some_and(u8::is_ascii_punctuation)
        {
            return Some(false);
        }
        if !host.bytes().all(|b| b == b'_') {
            return Some(false);
        }
        if self.read.as_bytes().get(host_start + host.len()) == Some(&b'\\') {
            return None;
        }
        let closes = self.read[host_start..]
            .chars()
            .next()
            .is_none_or(char::is_whitespace);
        let whitespace_after = matches!(self.read.as_bytes().get(host_start), Some(b' ' | b'\t'));
        let ends = self.last
            && host_start == self.start + self.len
            && closes
            && (self.trimmed_context || !whitespace_after);
        (!ends).then_some(true)
    }
}

fn invalid_host(
    read: &str,
    at: usize,
    host_start: usize,
    raw_host: &str,
    host: &str,
    second_label: bool,
    bare: bool,
) -> bool {
    let after_host = read.as_bytes().get(host_start + raw_host.len());
    let continued_after_underscore =
        raw_host.len() != host.len() && matches!(after_host, Some(b'/' | b'?' | b'#' | b'.'));
    let later_label_has_underscore = second_label
        && read
            .get(host_start + raw_host.len() + 1..)
            .is_some_and(|rest| {
                rest.split(|c: char| c.is_whitespace() || matches!(c, '/' | '?' | '#'))
                    .next()
                    .is_some_and(|label| label.contains('_'))
            });
    continued_after_underscore
        || later_label_has_underscore
        || second_label && read.get(at..at + 4) == Some("www.")
        || !bare && host.contains('_')
}

/// The host label at the start of `rest`, and whether a second label follows.
fn host(rest: &str) -> (&str, bool) {
    let len: usize = rest
        .chars()
        .take_while(|&c| c == '_' || !host_boundary(c))
        .map(char::len_utf8)
        .sum();
    let second = rest[len..]
        .strip_prefix('.')
        .and_then(|r| r.chars().next())
        .is_some_and(|c| c == '_' || !host_boundary(c));
    (&rest[..len], second)
}

fn host_boundary(ch: char) -> bool {
    ch != '-' && (ch.is_whitespace() || ch.is_punctuation() || ch.is_symbol())
}

/// comrak's `autolink_delim` without relaxed links: the length of `link`
/// once a trailing `<` run, punctuation, entity or unpaired `)` is off.
fn trim(link: &str) -> usize {
    let bytes = link.as_bytes();
    let mut end = link.find('<').unwrap_or(link.len());
    let head = link.get(..end).unwrap_or_default();
    let opening = head.matches('(').count();
    let mut closing = head.matches(')').count();
    while let Some(&last) = end.checked_sub(1).and_then(|at| bytes.get(at)) {
        match last {
            b'?' | b'!' | b'.' | b',' | b':' | b'*' | b'_' | b'~' | b'\'' | b'"' => end -= 1,
            b';' => {
                let name = bytes
                    .get(..end - 1)
                    .unwrap_or_default()
                    .iter()
                    .rev()
                    .take_while(|b| b.is_ascii_alphabetic())
                    .count();
                let amp = (end - 1).checked_sub(name + 1);
                end = match amp {
                    Some(at) if name > 0 && bytes.get(at) == Some(&b'&') => at,
                    _ => end - 1,
                };
            }
            b')' if closing > opening => {
                closing -= 1;
                end -= 1;
            }
            _ => break,
        }
    }
    end
}

fn split<'a>(
    arena: &'a comrak::Arena<'a>,
    node: &'a AstNode<'a>,
    text: &str,
    pos: Sourcepos,
    spans: &[(usize, usize)],
    escaped_prefix: bool,
) {
    let line = pos.start.line;
    let column = |offset: usize| pos.start.column + offset;
    let at = |from: usize, to: usize| Sourcepos::from((line, column(from), line, column(to) - 1));
    let text_node = |from: usize, to: usize, preserve_escapes| {
        arena.alloc(
            comrak::nodes::Ast::new_with_sourcepos(
                NodeValue::Text(
                    decode_source(
                        &text[from..to],
                        preserve_escapes,
                        escaped_before(text, from, escaped_prefix),
                    )
                    .into(),
                ),
                at(from, to),
            )
            .into(),
        )
    };
    let mut done = 0;
    for &(from, to) in spans {
        if done < from {
            node.insert_before(text_node(done, from, false));
        }
        let span = decode_source(
            &text[from..to],
            true,
            escaped_before(text, from, escaped_prefix),
        );
        let link = arena.alloc(
            comrak::nodes::Ast::new_with_sourcepos(
                NodeValue::Link(Box::new(NodeLink::new(
                    format!("http://{span}"),
                    String::new(),
                ))),
                at(from, to),
            )
            .into(),
        );
        link.append(text_node(from, to, true));
        node.insert_before(link);
        done = to;
    }
    if done < text.len() {
        node.insert_before(text_node(done, text.len(), false));
    }
    node.detach();
}

fn escaped_before(raw: &str, at: usize, escaped_prefix: bool) -> bool {
    let run = raw
        .as_bytes()
        .get(..at)
        .unwrap_or_default()
        .iter()
        .rev()
        .take_while(|&&b| b == b'\\')
        .count();
    (run == at && escaped_prefix) ^ (run % 2 == 1)
}

/// Comrak's text value decodes entities and punctuation escapes. A recovered
/// link keeps authored backslashes so the writer can spell its label and URL.
fn decode_source(raw: &str, preserve_escapes: bool, escaped_prefix: bool) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut at = 0;
    while let Some(ch) = raw.get(at..).and_then(|rest| rest.chars().next()) {
        if ch == '\\'
            && let Some(next) = raw.as_bytes().get(at + 1)
            && next.is_ascii_punctuation()
        {
            if preserve_escapes {
                out.push('\\');
            }
            out.push(char::from(*next));
            at += 2;
        } else if ch == '&'
            && !(at == 0 && escaped_prefix)
            && let Some((decoded, end)) = super::character_reference(raw, at)
        {
            out.push_str(&decoded);
            at = end;
        } else {
            out.push(ch);
            at += ch.len_utf8();
        }
    }
    out
}
