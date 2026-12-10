//! Recover cmark-gfm's bare HTTP URL after an invalid pointy autolink (carve#7212).
//! The ordinary comrak path stays untouched unless the input has a candidate.

use super::enclosing::enclosing;
use comrak::nodes::{AstNode, NodeLink, NodeValue, Sourcepos};
use finl_unicode::categories::CharacterCategories;

fn host_control(c: u8) -> bool {
    matches!(c, 1..=8 | 14..=31)
}

fn candidate_input(input: &str) -> bool {
    input.as_bytes().iter().any(|&b| host_control(b))
        && (input
            .as_bytes()
            .windows(7)
            .any(|w| w.eq_ignore_ascii_case(b"http://"))
            || input
                .as_bytes()
                .windows(8)
                .any(|w| w.eq_ignore_ascii_case(b"https://")))
}

/// A length-preserving reread that lets the URL tokenizer run before emphasis.
pub(super) struct Mask {
    text: String,
    pairs: Vec<(u8, u8)>,
}

impl Mask {
    pub(super) fn text(&self) -> &str {
        &self.text
    }

    pub(super) fn restore<'a>(&self, root: &'a AstNode<'a>) {
        for node in root.descendants() {
            let mut data = node.data.borrow_mut();
            match &mut data.value {
                NodeValue::Text(text) => {
                    if let Some(restored) = self.restored(text) {
                        *text = restored.into();
                    }
                }
                NodeValue::Code(code) => self.restore_string(&mut code.literal),
                NodeValue::CodeBlock(code) => self.restore_string(&mut code.literal),
                NodeValue::HtmlInline(text) => self.restore_string(text),
                NodeValue::HtmlBlock(html) => self.restore_string(&mut html.literal),
                NodeValue::Link(link) | NodeValue::Image(link) => {
                    self.restore_string(&mut link.url);
                    self.restore_string(&mut link.title);
                }
                _ => {}
            }
        }
    }

    fn restored(&self, text: &str) -> Option<String> {
        let mut out = None;
        for &(from, to) in &self.pairs {
            let current = out.as_deref().unwrap_or(text);
            if current.as_bytes().contains(&from) {
                out = Some(current.replace(char::from(from), &char::from(to).to_string()));
            }
        }
        out
    }

    fn restore_string(&self, text: &mut String) {
        if let Some(restored) = self.restored(text) {
            *text = restored;
        }
    }
}

pub(super) fn mask_split_urls<'a>(input: &str, root: &'a AstNode<'a>) -> Option<Mask> {
    if !candidate_input(input) {
        return None;
    }
    let starts: Vec<_> = std::iter::once(0)
        .chain(input.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    let mut positions = Vec::new();
    for LabeledText { node, in_label, .. } in text_nodes_with_labels(root, input, &starts) {
        let pos = node.data.borrow().sourcepos;
        let Some((start, end, _)) = source_range(input, &starts, pos) else {
            continue;
        };
        if !input.get(start..=end).is_some_and(candidate_input) {
            continue;
        }
        if !input
            .as_bytes()
            .get(end + 1)
            .is_some_and(|b| matches!(b, b'*' | b'~' | b'_'))
            || in_label
        {
            continue;
        }
        if let Some((from, to)) = split_url_span(input, start, end) {
            positions.extend((from..to).filter(|&at| {
                input
                    .as_bytes()
                    .get(at)
                    .is_some_and(|b| matches!(b, b'*' | b'~' | b'_'))
            }));
        }
    }
    Mask::new(input, positions)
}

fn split_url_span(input: &str, start: usize, end: usize) -> Option<(usize, usize)> {
    let raw = input.get(start..=end)?;
    let at = raw
        .bytes()
        .enumerate()
        .rev()
        .filter(|&(_, b)| matches!(b, b'h' | b'H'))
        .find_map(|(offset, _)| {
            let at = start + offset;
            let stop = url_end(input, at)?;
            (stop > end + 1).then_some((at, stop))
        })?;
    Some(at)
}

impl Mask {
    fn new(input: &str, mut positions: Vec<usize>) -> Option<Self> {
        if positions.is_empty() {
            return None;
        }
        positions.sort_unstable();
        positions.dedup();
        let mut bytes = input.as_bytes().to_vec();
        let mut pairs = Vec::new();
        for marker in *b"*~_" {
            if !positions.iter().any(|&at| bytes.get(at) == Some(&marker)) {
                continue;
            }
            let sentinel =
                (14..=31).find(|&b| !bytes.contains(&b) && !pairs.iter().any(|&(s, _)| s == b))?;
            for &at in &positions {
                if let Some(byte) = bytes.get_mut(at)
                    && *byte == marker
                {
                    *byte = sentinel;
                }
            }
            pairs.push((sentinel, marker));
        }
        Some(Self {
            text: String::from_utf8(bytes).ok()?,
            pairs,
        })
    }
}

/// `CommonMark` counts U+007F as an ASCII control character, which no pointy autolink holds; comrak takes it into
/// the URL, so such a link is its source text again.
pub(super) fn drop_control_autolinks<'a>(
    arena: &'a comrak::Arena<'a>,
    root: &'a AstNode<'a>,
    input: &str,
) {
    if !input.contains('\u{7f}') {
        return;
    }
    let starts: Vec<_> = std::iter::once(0)
        .chain(input.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    let links: Vec<_> = root
        .descendants()
        .filter(|node| matches!(&node.data.borrow().value, NodeValue::Link(_)))
        .collect();
    for link in links {
        let pos = link.data.borrow().sourcepos;
        let Some((start, end, _)) = source_range(input, &starts, pos) else {
            continue;
        };
        let Some(raw) = input.get(start..=end) else {
            continue;
        };
        if raw.starts_with('<') && raw.ends_with('>') && raw.contains('\u{7f}') {
            let text = arena.alloc(NodeValue::Text(raw.to_owned().into()).into());
            text.data.borrow_mut().sourcepos = pos;
            link.insert_before(text);
            link.detach();
        }
    }
}

/// The offsets of the `<` of each pointy autolink [`drop_control_autolinks`] would make text again. In GFM an
/// extended autolink reads that text (carve-rs#5735), so the reread escapes the `<` and comrak reads it as text.
pub(super) fn control_autolink_starts<'a>(root: &'a AstNode<'a>, input: &str) -> Vec<usize> {
    let starts: Vec<_> = std::iter::once(0)
        .chain(input.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    root.descendants()
        .filter(|node| matches!(&node.data.borrow().value, NodeValue::Link(_)))
        .filter_map(|link| {
            let (start, end, _) = source_range(input, &starts, link.data.borrow().sourcepos)?;
            let raw = input.get(start..=end)?;
            let url = raw.strip_prefix('<')?.strip_suffix('>')?;
            (url.contains('\u{7f}') && extended_url(url)).then_some(start)
        })
        .collect()
}

/// The offsets of the scheme colon of each extended autolink comrak reads where micromark reads text: an `ftp://`
/// scheme, or a host that opens with U+007F. The reread escapes that colon, so comrak reads the URL as text too.
pub(super) fn refused_url_colons<'a>(root: &'a AstNode<'a>, input: &str) -> Vec<usize> {
    let starts: Vec<_> = std::iter::once(0)
        .chain(input.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    root.descendants()
        .filter(|node| matches!(&node.data.borrow().value, NodeValue::Link(_)))
        .filter_map(|link| {
            let (start, end, _) = source_range(input, &starts, link.data.borrow().sourcepos)?;
            let raw = input.get(start..=end)?;
            let scheme = raw.find("://")?;
            let refused = match raw.get(..scheme)?.to_ascii_lowercase().as_str() {
                "ftp" => true,
                "http" | "https" => !extended_url(raw),
                _ => false,
            };
            refused.then_some(start + scheme)
        })
        .collect()
}

pub(super) fn may_refuse_url(input: &str) -> bool {
    input.contains('\u{7f}')
        || input
            .as_bytes()
            .windows(6)
            .any(|w| w.eq_ignore_ascii_case(b"ftp://"))
}

/// Whether the extended autolink scan reads `url` as a link: an HTTP scheme and a host that does not open with U+007F.
fn extended_url(url: &str) -> bool {
    let lower = url.get(..8).unwrap_or(url).to_ascii_lowercase();
    let host = if lower.starts_with("https://") {
        8
    } else if lower.starts_with("http://") {
        7
    } else {
        return false;
    };
    url.as_bytes().get(host).is_some_and(|&b| b != 0x7f)
}

/// Keep `CommonMark` imports on their original path.
pub(super) fn recover_gfm<'a>(
    arena: &'a comrak::Arena<'a>,
    root: &'a AstNode<'a>,
    input: &str,
    gfm: bool,
) {
    if gfm {
        recover(arena, root, input);
    }
}

/// Turn the exact text span the JS GFM tokenizer claims into a link node.
fn recover<'a>(arena: &'a comrak::Arena<'a>, root: &'a AstNode<'a>, input: &str) {
    if !candidate_input(input) {
        return;
    }
    let starts: Vec<_> = std::iter::once(0)
        .chain(input.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    unwrap_escaped_host_links(arena, root, input, &starts);
    let nodes = text_nodes_with_labels(root, input, &starts);
    for LabeledText {
        node,
        in_label,
        in_table,
    } in nodes
    {
        let (text, pos) = {
            let data = node.data.borrow();
            let NodeValue::Text(text) = &data.value else {
                continue;
            };
            (text.to_string(), data.sourcepos)
        };
        if !candidate_input(&text) {
            continue;
        }
        let raw = source_text(input, &starts, pos);
        if let Some(parts) = split_urls(&text, raw.map(|(r, _)| r), in_label, in_table) {
            let column = pos
                .start
                .column
                .saturating_sub(usize::from(raw.is_some_and(|(_, escaped)| escaped)));
            replace(arena, node, pos, column, parts);
        }
    }
}

/// Comrak accepts a backslash in this host where merged carve-js keeps text.
fn unwrap_escaped_host_links<'a>(
    arena: &'a comrak::Arena<'a>,
    root: &'a AstNode<'a>,
    input: &str,
    starts: &[usize],
) {
    let links: Vec<_> = root
        .descendants()
        .filter(|node| matches!(node.data.borrow().value, NodeValue::Link(_)))
        .collect();
    for node in links {
        let pos = node.data.borrow().sourcepos;
        let Some((raw, _)) = source_text(input, starts, pos) else {
            continue;
        };
        let candidate = raw.strip_prefix('<').unwrap_or(raw);
        if raw.starts_with('[') || !escaped_control_host(candidate) {
            continue;
        }
        let Some(child) = node.first_child() else {
            continue;
        };
        let value = match &child.data.borrow().value {
            NodeValue::Text(text) => unescape_markdown(text),
            _ => continue,
        };
        let replacement = arena.alloc(NodeValue::Text(value.into()).into());
        replacement.data.borrow_mut().sourcepos = pos;
        node.insert_before(replacement);
        node.detach();
    }
}

fn escaped_control_host(raw: &str) -> bool {
    let scheme = if raw
        .get(..8)
        .is_some_and(|s| s.eq_ignore_ascii_case("https://"))
    {
        8
    } else if raw
        .get(..7)
        .is_some_and(|s| s.eq_ignore_ascii_case("http://"))
    {
        7
    } else {
        return false;
    };
    if !raw.as_bytes().get(scheme).is_some_and(|&b| host_control(b)) {
        return false;
    }
    for ch in raw[scheme + 1..].chars() {
        if ch == '\\' {
            return true;
        }
        if host_boundary(ch) && !matches!(ch, '.' | '_') {
            break;
        }
    }
    false
}

fn unescape_markdown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && chars.peek().is_some_and(char::is_ascii_punctuation) {
            out.push(chars.next().unwrap_or(ch));
        } else {
            out.push(ch);
        }
    }
    out
}

fn byte_at(starts: &[usize], line: usize, column: usize) -> Option<usize> {
    starts
        .get(line.checked_sub(1)?)?
        .checked_add(column.checked_sub(1)?)
}

fn source_text<'a>(input: &'a str, starts: &[usize], pos: Sourcepos) -> Option<(&'a str, bool)> {
    let (start, end, leading_escape) = source_range(input, starts, pos)?;
    Some((input.get(start..end.checked_add(1)?)?, leading_escape))
}

fn source_range(input: &str, starts: &[usize], pos: Sourcepos) -> Option<(usize, usize, bool)> {
    let mut start = byte_at(starts, pos.start.line, pos.start.column)?;
    let end = byte_at(starts, pos.end.line, pos.end.column)?;
    let leading_escape = escaped(input, start);
    if leading_escape {
        start = start.checked_sub(1)?;
    }
    Some((start, end, leading_escape))
}

struct LabeledText<'a> {
    node: &'a AstNode<'a>,
    in_label: bool,
    in_table: bool,
}

fn text_nodes_with_labels<'a>(
    root: &'a AstNode<'a>,
    input: &str,
    starts: &[usize],
) -> Vec<LabeledText<'a>> {
    let mut nodes = Vec::new();
    for block in root.descendants().filter(|n| {
        matches!(
            n.data.borrow().value,
            NodeValue::Paragraph | NodeValue::Heading(_) | NodeValue::TableCell
        )
    }) {
        let in_table = matches!(block.data.borrow().value, NodeValue::TableCell);
        let mut depth = 0;
        for (node, media) in enclosing(block, is_media).skip(1) {
            if media.is_some() {
                continue;
            }
            let data = node.data.borrow();
            let NodeValue::Text(text) = &data.value else {
                continue;
            };
            nodes.push(LabeledText {
                node,
                in_label: depth > 0,
                in_table,
            });
            let authored =
                source_text(input, starts, data.sourcepos).map_or(text.as_ref(), |(raw, _)| raw);
            advance_label_depth(authored, &mut depth);
        }
    }
    nodes
}

fn is_media<'a>(node: &'a AstNode<'a>) -> bool {
    matches!(
        node.data.borrow().value,
        NodeValue::Link(_) | NodeValue::Image(_)
    )
}

fn advance_label_depth(authored: &str, depth: &mut usize) {
    for (at, ch) in authored.char_indices() {
        if escaped(authored, at) {
            continue;
        }
        match ch {
            '[' => *depth += 1,
            ']' => *depth = depth.saturating_sub(1),
            _ => {}
        }
    }
}

fn escaped(raw: &str, at: usize) -> bool {
    raw.as_bytes().get(..at).is_some_and(|prefix| {
        !prefix
            .iter()
            .rev()
            .take_while(|&&b| b == b'\\')
            .count()
            .is_multiple_of(2)
    })
}

#[derive(Clone, Copy)]
enum Part<'a> {
    Text(&'a str, usize),
    Url(&'a str, usize),
}

fn split_urls<'a>(
    text: &'a str,
    raw: Option<&'a str>,
    in_label: bool,
    table: bool,
) -> Option<Vec<Part<'a>>> {
    let mut parts = Vec::new();
    let map = SourceMap::new(text, raw, table);
    let mut label_depth = usize::from(in_label);
    let mut from = 0;
    let mut at = 0;
    while at < text.len() {
        let ch = text[at..].chars().next()?;
        if map.authored.get(at).copied().unwrap_or(false) {
            if ch == '[' {
                label_depth += 1;
            }
            if ch == ']' {
                label_depth = label_depth.saturating_sub(1);
            }
        }
        if label_depth == 0
            && matches!(ch, 'h' | 'H')
            && let Some((end, url, source_len, terminal_semi)) = map.url_at(text, at)
        {
            if from < at {
                parts.push(Part::Text(&text[from..at], map.source_len(from, at)));
            }
            parts.push(Part::Url(url, source_len));
            if terminal_semi {
                parts.push(Part::Text(";", 1));
            }
            from = end;
            at = end;
        } else {
            at += ch.len_utf8();
        }
    }
    if parts.is_empty() {
        return None;
    }
    if from < text.len() {
        parts.push(Part::Text(&text[from..], map.source_len(from, text.len())));
    }
    Some(parts)
}

struct SourceMap<'a> {
    raw: Option<&'a str>,
    table: bool,
    /// Matching character boundaries in decoded text and authored source.
    boundaries: Vec<(usize, usize)>,
    authored: Vec<bool>,
}

impl<'a> SourceMap<'a> {
    fn new(text: &str, raw: Option<&'a str>, table: bool) -> Self {
        let mut map = Self {
            raw,
            table,
            boundaries: vec![(0, 0)],
            authored: vec![false; text.len()],
        };
        let (mut source, mut decoded) = (0, 0);
        while let Some(d) = text.get(decoded..).and_then(|s| s.chars().next()) {
            if let Some((source_len, decoded_len)) = raw
                .and_then(|r| r.get(source..))
                .zip(text.get(decoded..))
                .and_then(|(r, t)| entity_decoded_len(r, t))
            {
                let end = decoded + decoded_len;
                for ch in text.get(decoded..end).unwrap_or_default().chars() {
                    decoded += ch.len_utf8();
                    map.boundaries
                        .push((decoded, source + usize::from(decoded == end) * source_len));
                }
                source += source_len;
                continue;
            }
            let s = raw
                .and_then(|r| r.get(source..))
                .and_then(|r| r.chars().next());
            if matches!(d, '[' | ']')
                && s == Some(d)
                && let Some(mark) = map.authored.get_mut(decoded)
            {
                *mark = true;
            }
            source += raw
                .and_then(|r| r.get(source..))
                .map_or(d.len_utf8(), |r| source_advance(r, d));
            decoded += d.len_utf8();
            map.boundaries.push((decoded, source));
        }
        map
    }

    fn source_at(&self, decoded: usize) -> Option<usize> {
        self.boundaries
            .binary_search_by_key(&decoded, |&(d, _)| d)
            .ok()
            .and_then(|at| self.boundaries.get(at).map(|&(_, s)| s))
    }

    fn decoded_at(&self, source: usize) -> Option<usize> {
        let at = self.boundaries.partition_point(|&(_, s)| s < source);
        self.boundaries
            .get(at)
            .and_then(|&(d, s)| (s == source).then_some(d))
    }

    fn source_len(&self, start: usize, end: usize) -> usize {
        self.source_at(start)
            .zip(self.source_at(end))
            .map_or(end - start, |(from, to)| {
                let raw = self.raw.and_then(|r| r.get(from..to)).unwrap_or_default();
                to.saturating_sub(from) - usize::from(self.table) * raw.matches("\\|").count()
            })
    }

    fn url_at(&self, text: &'a str, start: usize) -> Option<(usize, &'a str, usize, bool)> {
        let Some(raw) = self.raw else {
            return url_end(text, start).map(|end| (end, &text[start..end], end - start, false));
        };
        let source_start = self.source_at(start)?;
        let source_end = url_end(raw, source_start)?;
        let terminal_semi = self.decoded_at(source_end).is_none()
            && raw.get(source_end..source_end + 1) == Some(";");
        let end = self.decoded_at(source_end + usize::from(terminal_semi))?;
        let authored = raw.get(source_start..source_end)?;
        let decoded = text.get(start..end)?;
        let url = if authored.contains('&') && authored != decoded {
            authored
        } else {
            decoded
        };
        let source_len =
            source_end - source_start - usize::from(self.table) * authored.matches("\\|").count();
        Some((end, url, source_len, terminal_semi))
    }
}

fn source_advance(raw: &str, ch: char) -> usize {
    if raw.starts_with('\\') && raw.chars().nth(1) == Some(ch) {
        return 1 + ch.len_utf8();
    }
    raw.chars().next().map_or(ch.len_utf8(), char::len_utf8)
}

fn entity_decoded_len(raw: &str, decoded: &str) -> Option<(usize, usize)> {
    if !raw.starts_with('&') {
        return None;
    }
    let end = raw.find(';')?;
    let authored = raw.get(..=end)?;
    if decoded.starts_with(authored) {
        return None;
    }
    if let Some(entity) = entities::ENTITIES.iter().find(|e| e.entity == authored) {
        return decoded
            .starts_with(entity.characters)
            .then_some((authored.len(), entity.characters.len()));
    }
    let number = authored.strip_prefix("&#")?.strip_suffix(';')?;
    let (radix, digits) = number
        .strip_prefix('x')
        .or_else(|| number.strip_prefix('X'))
        .map_or((10, number), |d| (16, d));
    let valid_length = if radix == 16 { 1..=6 } else { 1..=7 };
    if !valid_length.contains(&digits.len()) {
        return None;
    }
    let codepoint = u32::from_str_radix(digits, radix).ok()?;
    let ch = if codepoint == 0 || (0xD800..=0xDFFF).contains(&codepoint) {
        '\u{FFFD}'
    } else {
        char::from_u32(codepoint).unwrap_or('\u{FFFD}')
    };
    decoded
        .starts_with(ch)
        .then_some((authored.len(), ch.len_utf8()))
}

fn url_end(text: &str, start: usize) -> Option<usize> {
    if start > 0
        && text
            .as_bytes()
            .get(start - 1)
            .is_some_and(u8::is_ascii_alphabetic)
    {
        return None;
    }
    let rest = text.get(start..)?;
    let scheme = if rest.get(..8)?.eq_ignore_ascii_case("https://") {
        8
    } else if rest.get(..7)?.eq_ignore_ascii_case("http://") {
        7
    } else {
        return None;
    };
    let mut end = scheme;
    for (offset, ch) in rest[scheme..].char_indices() {
        if ch == '<' || ch.is_whitespace() {
            break;
        }
        end = scheme + offset + ch.len_utf8();
    }
    let end = trim_tail(rest, end);
    if end <= scheme
        || !rest.as_bytes().get(..end)?.iter().any(|&b| host_control(b))
        || !valid_host(&rest[scheme..end])
    {
        return None;
    }
    Some(start + end)
}

fn host_boundary(ch: char) -> bool {
    ch != '-' && (ch.is_whitespace() || ch.is_punctuation() || ch.is_symbol())
}

fn valid_host(url: &str) -> bool {
    let mut dots = 0;
    let mut last_underscore = false;
    let mut previous_underscore = false;
    for ch in url.chars() {
        if ch == '\\' {
            return false;
        }
        if ch == '.' {
            previous_underscore = last_underscore;
            last_underscore = false;
            dots += 1;
        } else if ch == '_' {
            last_underscore = true;
        } else if host_boundary(ch) {
            break;
        }
    }
    dots > 10 || !(last_underscore || previous_underscore)
}

fn trailing(ch: char) -> bool {
    matches!(
        ch,
        '!' | '"' | '\'' | '*' | ',' | '.' | ':' | ';' | '?' | '_' | '~'
    )
}

fn trim_tail(url: &str, mut end: usize) -> usize {
    let opened = url[..end].bytes().filter(|&b| b == b'(').count();
    let mut closed = url[..end].bytes().filter(|&b| b == b')').count();
    while let Some(ch) = url[..end].chars().next_back() {
        if ch == ')' && closed > opened {
            closed -= 1;
        } else if ch == ';'
            && let Some(start) = entity_start(&url[..end])
        {
            end = start;
            continue;
        } else if !trailing(ch) {
            break;
        }
        end -= ch.len_utf8();
    }
    end
}

fn entity_start(url: &str) -> Option<usize> {
    let end = url.len().checked_sub(1)?;
    let start = url[..end].rfind('&')?;
    let name = &url[start + 1..end];
    (!name.is_empty() && name.bytes().all(|b| b.is_ascii_alphabetic())).then_some(start)
}

fn replace<'a>(
    arena: &'a comrak::Arena<'a>,
    node: &'a AstNode<'a>,
    pos: Sourcepos,
    column: usize,
    parts: Vec<Part<'_>>,
) {
    let mut offset = 0;
    for part in parts {
        let source_len = match part {
            Part::Text(_, len) | Part::Url(_, len) => len,
        };
        let value = match part {
            Part::Text(text, _) => NodeValue::Text(text.to_owned().into()),
            Part::Url(url, _) => NodeValue::Link(Box::new(NodeLink::new(url, String::new()))),
        };
        let text = match part {
            Part::Text(text, _) | Part::Url(text, _) => text,
        };
        let new = arena.alloc(value.into());
        new.data.borrow_mut().sourcepos = Sourcepos::from((
            pos.start.line,
            column + offset,
            pos.start.line,
            column + offset + source_len - 1,
        ));
        if matches!(part, Part::Url(_, _)) {
            let child = arena.alloc(NodeValue::Text(text.to_owned().into()).into());
            child.data.borrow_mut().sourcepos = new.data.borrow().sourcepos;
            new.append(child);
        }
        node.insert_before(new);
        offset += source_len;
    }
    node.detach();
}
