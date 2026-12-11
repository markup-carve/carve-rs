//! comrak 1.2 links a bare `www.` only when its host holds a dot; GitHub and
//! micromark also link a one-label host such as `www.foo`. This links those
//! spans, with comrak's start and trailing-punctuation rules.

use super::enclosing::enclosing;
use comrak::nodes::{AstNode, NodeLink, NodeValue, Sourcepos};
use finl_unicode::categories::CharacterCategories;

pub(super) fn link<'a>(arena: &'a comrak::Arena<'a>, root: &'a AstNode<'a>, read: &str) {
    if !read.contains("www.") {
        return;
    }
    let starts: Vec<usize> = std::iter::once(0)
        .chain(read.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    let is_media = |n: &'a AstNode<'a>| {
        matches!(
            n.data.borrow().value,
            NodeValue::Link(_) | NodeValue::Image(_)
        )
    };
    let nodes: Vec<_> = enclosing(root, is_media)
        .filter(|(node, media)| {
            media.is_none()
                && matches!(&node.data.borrow().value, NodeValue::Text(t) if t.contains("www."))
        })
        .map(|(node, _)| node)
        .collect();
    for node in nodes {
        let (text, pos) = {
            let data = node.data.borrow();
            let NodeValue::Text(text) = &data.value else {
                continue;
            };
            (text.to_string(), data.sourcepos)
        };
        if pos.start.line != pos.end.line {
            continue;
        }
        let Some(start) = starts
            .get(pos.start.line.wrapping_sub(1))
            .map(|line| line + pos.start.column - 1)
        else {
            continue;
        };
        let Some(end) = starts
            .get(pos.end.line.wrapping_sub(1))
            .and_then(|line| line.checked_add(pos.end.column))
        else {
            continue;
        };
        let Some(raw) = read.get(start..end) else {
            continue;
        };
        if raw != text && !raw.contains('\\') {
            continue;
        }
        let context = inline_start(node, &starts).unwrap_or(start);
        let spans = spans(read, context, start, raw.len(), ends_block(node));
        if !spans.is_empty() {
            let escaped_prefix = read[..start]
                .bytes()
                .rev()
                .take_while(|&b| b == b'\\')
                .count()
                % 2
                == 1;
            split(arena, node, raw, pos, &spans, escaped_prefix);
        }
    }
}

/// Start of the inline container; an unclosed label may precede this text node.
fn inline_start(node: &AstNode<'_>, starts: &[usize]) -> Option<usize> {
    let mut at = node.parent();
    while let Some(parent) = at {
        if matches!(
            parent.data.borrow().value,
            NodeValue::Paragraph | NodeValue::Heading(_) | NodeValue::TableCell
        ) {
            let pos = parent.data.borrow().sourcepos.start;
            return starts
                .get(pos.line.checked_sub(1)?)
                .map(|base| base + pos.column - 1);
        }
        at = parent.parent();
    }
    None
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
fn spans(read: &str, context: usize, start: usize, len: usize, last: bool) -> Vec<(usize, usize)> {
    let node = Node {
        read,
        context,
        start,
        len,
        last,
    };
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = read
        .get(start + from..start + len)
        .and_then(|t| t.find("www."))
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

/// A text node whose source is `read[start..start + len]`; `last` when no
/// inline follows it in its block.
struct Node<'r> {
    read: &'r str,
    context: usize,
    start: usize,
    len: usize,
    last: bool,
}

impl Node<'_> {
    /// The source end of the link a `www.` at text offset `i` opens.
    fn span_end(&self, i: usize) -> Option<usize> {
        let (read, at) = (self.read, self.start + i);
        let before = at
            .checked_sub(1)
            .and_then(|b| read.as_bytes().get(b).copied());
        if before.is_some_and(|b| !b.is_ascii_whitespace() && !b"*_~([".contains(&b))
            || unclosed_bracket(read.as_bytes().get(self.context..at)?)
        {
            return None;
        }
        let host_start = at + 4;
        let (host, second_label) = host(read.get(host_start..)?);
        let bare = self.bare(host, host_start, before)?;
        if second_label || !bare && host.contains('_') {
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
    fn bare(&self, host: &str, host_start: usize, before: Option<u8>) -> Option<bool> {
        if !host.bytes().all(|b| b == b'_') {
            return Some(false);
        }
        let closes = self.read[host_start..]
            .chars()
            .next()
            .is_none_or(char::is_whitespace);
        let ends = self.last && host_start == self.start + self.len && closes;
        (before != Some(b'[') && !ends).then_some(true)
    }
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

/// Whether `text` leaves a `[` open: comrak and micromark link no `www.`
/// after it.
fn unclosed_bracket(text: &[u8]) -> bool {
    let mut depth = 0usize;
    let mut escaped = false;
    let mut at = 0;
    while let Some(&b) = text.get(at) {
        if b == b'`' && !escaped {
            let width = text[at..].iter().take_while(|&&c| c == b'`').count();
            let close = (at + width..text.len()).find(|&i| {
                text[i..].starts_with(&text[at..at + width])
                    && text.get(i + width) != Some(&b'`')
                    && text.get(i.wrapping_sub(1)) != Some(&b'`')
            });
            if let Some(close) = close {
                at = close + width;
                escaped = false;
                continue;
            }
        }
        match b {
            b'[' if !escaped => depth += 1,
            b']' if !escaped => depth = depth.saturating_sub(1),
            _ => {}
        }
        escaped = b == b'\\' && !escaped;
        at += 1;
    }
    depth > 0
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
