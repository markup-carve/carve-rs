//! Opt-in dollar math with the 0.1 rules (carve#7155), ported from carve-js
//! `import/src/gfm-dollar-math.ts`. Comrak pairs the dollars; the formula is
//! read again from the source, where the container prefixes are the only
//! thing a line loses, and checked against the 0.1 rules.

use comrak::nodes::{Node, NodeValue};
use std::borrow::Cow;

/// What a comrak math span becomes.
pub(super) enum Formula {
    Math {
        display: bool,
        value: String,
    },
    /// The 0.1 rules read the span as text.
    Text(String),
}

/// The formula of `node` in `block`, read from `text` with its 1-based line `starts`.
pub(super) fn formula(
    node: Node<'_>,
    block: Node<'_>,
    text: &str,
    starts: &[usize],
) -> Option<Formula> {
    let (start, end) = span(node, starts)?;
    let raw = text.get(start..end)?;
    let display = matches!(&node.data.borrow().value, NodeValue::Math(math) if math.display_math);
    let source = without_prefixes(raw, block, |containers| {
        if !display {
            return 0;
        }
        let prefix = text[..start].rsplit('\n').next().unwrap_or_default();
        let opener = strip_line(prefix, containers);
        if opener.trim().is_empty() {
            opener.len()
        } else {
            0
        }
    });
    if closer(text.get(start..block_end(block, text, starts)?)?, display) != Some(end - start) {
        return Some(Formula::Text(source));
    }
    let mark = if display { 2 } else { 1 };
    let body = source.get(mark..source.len().checked_sub(mark)?)?;
    let after = text.get(end..).and_then(|rest| rest.chars().next());
    Some(read(&source, body, display, after))
}

/// The byte range of `node` in its text.
pub(super) fn span(node: Node<'_>, starts: &[usize]) -> Option<(usize, usize)> {
    let pos = node.data.borrow().sourcepos;
    let start = starts
        .get(pos.start.line.checked_sub(1)?)?
        .checked_add(pos.start.column.checked_sub(1)?)?;
    let end = starts
        .get(pos.end.line.checked_sub(1)?)?
        .checked_add(pos.end.column)?;
    Some((start, end))
}

fn read(source: &str, body: &str, display: bool, after: Option<char>) -> Formula {
    if !valid(body, display, after) {
        return Formula::Text(source.to_owned());
    }
    let code = only_code(body);
    let number = !body.is_empty()
        && body
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == ',');
    if !display && code.is_none() && number {
        return Formula::Text(source.to_owned());
    }
    let value = code.unwrap_or_else(|| body.to_owned());
    let value = if display {
        display_value(&value).to_owned()
    } else {
        value
    };
    Formula::Math { display, value }
}

/// The 0.1 rules comrak does not check: an inline body neither starts nor ends
/// with whitespace and no digit follows its closer; a display body holds no
/// dollar outside its code spans and escapes.
fn valid(body: &str, display: bool, after: Option<char>) -> bool {
    if display {
        return !loose_dollar(body);
    }
    let edge = |c: Option<char>| c.is_none_or(char::is_whitespace);
    !edge(body.chars().next())
        && !edge(body.chars().next_back())
        && !after.is_some_and(|c| c.is_ascii_digit())
}

fn loose_dollar(body: &str) -> bool {
    let bytes = body.as_bytes();
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'\\' if bytes.get(at + 1).is_some_and(u8::is_ascii_punctuation) => at += 2,
            b'`' => at = code_span_end(body, at).unwrap_or(at + run(bytes, at)),
            b'$' => return true,
            _ => at += 1,
        }
    }
    false
}

/// The end offset of `block`.
fn block_end(block: Node<'_>, text: &str, starts: &[usize]) -> Option<usize> {
    let pos = block.data.borrow().sourcepos;
    let end = starts
        .get(pos.end.line.checked_sub(1)?)?
        .checked_add(pos.end.column)?;
    Some(end.min(text.len()))
}

/// Where the 0.1 reading closes the math that opens `text`: code spans and
/// escapes hide their dollars, and a code span may run past comrak's closer.
fn closer(text: &str, display: bool) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut at = if display { 2 } else { 1 };
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'\\' if bytes.get(at + 1).is_some_and(u8::is_ascii_punctuation) => at += 2,
            b'`' => at = code_span_end(text, at).unwrap_or(at + run(bytes, at)),
            b'$' if display => return (bytes.get(at + 1) == Some(&b'$')).then_some(at + 2),
            b'$' => return Some(at + 1),
            _ => at += 1,
        }
    }
    None
}

fn run(bytes: &[u8], at: usize) -> usize {
    bytes
        .get(at..)
        .unwrap_or_default()
        .iter()
        .take_while(|&&b| b == b'`')
        .count()
}

/// The end of the code span that opens at `at`: a closing run of the same length.
fn code_span_end(text: &str, at: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let open = run(bytes, at);
    let mut scan = at + open;
    while scan < bytes.len() {
        let length = run(bytes, scan);
        if length == 0 {
            scan += 1;
        } else if length == open {
            return Some(scan + length);
        } else {
            scan += length;
        }
    }
    None
}

/// A body that is one code span is the span's content, as `CommonMark` reads it.
fn only_code(body: &str) -> Option<String> {
    if !body.starts_with('`') || code_span_end(body, 0)? != body.len() {
        return None;
    }
    let open = run(body.as_bytes(), 0);
    let inner = body
        .get(open..body.len() - open)?
        .replace(['\n', '\r'], " ");
    let padded = inner.len() >= 2
        && inner.starts_with(' ')
        && inner.ends_with(' ')
        && inner.contains(|c| c != ' ');
    Some(if padded {
        inner[1..inner.len() - 1].to_owned()
    } else {
        inner
    })
}

/// A display body loses its edge line endings, then one padding space per side.
fn display_value(value: &str) -> &str {
    let mut trimmed = value;
    if let Some(at) = trimmed.find('\n')
        && trimmed[..at].trim_matches([' ', '\t']).is_empty()
    {
        trimmed = &trimmed[at + 1..];
    }
    if let Some(at) = trimmed.rfind('\n')
        && trimmed[at + 1..].trim_matches([' ', '\t']).is_empty()
    {
        trimmed = &trimmed[..at];
    }
    let padded = trimmed.len() >= 2
        && trimmed.starts_with(' ')
        && trimmed.ends_with(' ')
        && trimmed.contains(|c| c != ' ');
    if padded {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    }
}

/// The containers of `node`, outermost first: a quote, or the content indent of a list item.
fn containers(node: Node<'_>) -> Vec<Option<usize>> {
    let mut found: Vec<Option<usize>> = node
        .ancestors()
        .filter_map(|n| match &n.data.borrow().value {
            NodeValue::BlockQuote => Some(None),
            NodeValue::Item(item) => Some(Some(item.marker_offset + item.padding)),
            _ => None,
        })
        .collect();
    found.reverse();
    found
}

/// `raw` with the container prefixes of each line after the first removed,
/// and the opener's `indent` of a display formula.
fn without_prefixes(
    raw: &str,
    block: Node<'_>,
    indent: impl FnOnce(&[Option<usize>]) -> usize,
) -> String {
    if !raw.contains('\n') {
        return raw.to_owned();
    }
    let containers = containers(block);
    let indent = indent(&containers);
    let mut lines = raw.split('\n');
    let mut out = String::with_capacity(raw.len());
    out.push_str(lines.next().unwrap_or_default());
    for line in lines {
        out.push('\n');
        let (content, column) = expanded_content(line, &containers);
        push_dedented(&mut out, &content, indent, column);
    }
    out
}

fn push_dedented(out: &mut String, line: &str, indent: usize, mut column: usize) {
    if indent == 0 {
        out.push_str(line);
        return;
    }
    let mut leading = 0;
    let mut cut = 0;
    for (at, ch) in line.char_indices() {
        let width = match ch {
            ' ' => 1,
            '\t' => 4 - column % 4,
            _ => break,
        };
        leading += width;
        column += width;
        cut = at + ch.len_utf8();
    }
    out.extend(std::iter::repeat_n(' ', leading.saturating_sub(indent)));
    out.push_str(&line[cut..]);
}

/// The content of a formula line after its container prefixes, and its column. A list
/// indent ends inside a tab as `CommonMark` reads it: the rest of the tab becomes spaces.
fn expanded_content<'l>(line: &'l str, containers: &[Option<usize>]) -> (Cow<'l, str>, usize) {
    let mut rest: Cow<'l, str> = Cow::Borrowed(line);
    let mut column = 0;
    for container in containers {
        let Some(width) = container else {
            let stripped = strip_line(&rest, std::slice::from_ref(container));
            if stripped.len() == rest.len() {
                break;
            }
            column += rest.len() - stripped.len();
            rest = Cow::Owned(stripped.to_owned());
            continue;
        };
        let Some((cut, over, end)) = indent_cut(&rest, column, *width) else {
            // A lazy line has no list prefix to remove.
            break;
        };
        rest = Cow::Owned(format!("{}{}", " ".repeat(over), &rest[cut..]));
        column = end - over;
    }
    (rest, column)
}

/// The byte where `width` columns of indentation from `column` end, the columns a
/// tab took past them, and the column after that tab.
fn indent_cut(line: &str, mut column: usize, width: usize) -> Option<(usize, usize, usize)> {
    let goal = column + width;
    for (at, ch) in line.char_indices() {
        if column >= goal {
            return Some((at, column - goal, column));
        }
        column += match ch {
            ' ' => 1,
            '\t' => 4 - column % 4,
            _ => return None,
        };
    }
    (column >= goal).then_some((line.len(), column - goal, column))
}

fn strip_line<'l>(mut line: &'l str, containers: &[Option<usize>]) -> &'l str {
    for container in containers {
        match container {
            None => {
                let indent = line.len() - line.trim_start_matches(' ').len();
                let Some(rest) = line.get(indent.min(3)..).and_then(|r| r.strip_prefix('>')) else {
                    // A lazy line keeps the rest of its text.
                    return line;
                };
                line = rest.strip_prefix(' ').unwrap_or(rest);
            }
            Some(width) => {
                let indent = line.len() - line.trim_start_matches(' ').len();
                if indent < *width {
                    // A lazy line has no list prefix to remove.
                    return line;
                }
                line = &line[*width..];
            }
        }
    }
    line
}

/// A dollar span the carve-js construct reads, as byte offsets in its paragraph text.
pub(super) struct Found {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) formula: Formula,
}

/// A range of a math-off parse whose dollars no math opener sees, and the
/// offset of the construct's opener: a link whose `[` a formula holds is no link.
pub(super) struct Hidden {
    opener: usize,
    start: usize,
    end: usize,
}

impl Hidden {
    pub(super) fn start(&self) -> usize {
        self.start
    }
}

/// The dollar spans of a paragraph `text` in the carve-js construct order:
/// an escape, a code span or a `hidden` range (autolink, raw HTML, link
/// destination) that opens first hides its dollars; a math opener that comes
/// first hides what its body holds.
pub(super) fn scan(text: &str, hidden: &[Hidden]) -> Vec<Found> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut hidden = hidden.iter().peekable();
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        while hidden.next_if(|range| range.start < at).is_some() {}
        if let Some(range) = hidden.next_if(|range| range.start == at)
            && !holds(&found, range.opener)
        {
            at = range.end.max(at + 1);
            continue;
        }
        at = match byte {
            b'\\' if bytes.get(at + 1).is_some_and(u8::is_ascii_punctuation) => at + 2,
            b'`' => code_span_end(text, at).unwrap_or(at + run(bytes, at)),
            b'$' => match attempt(text, at) {
                Some(span) => {
                    let end = span.end;
                    found.push(span);
                    end
                }
                None => at + 1,
            },
            _ => at + 1,
        };
    }
    found
}

/// Whether a span of `found`, in source order, holds `at`.
fn holds(found: &[Found], at: usize) -> bool {
    let index = found.partition_point(|span| span.start <= at);
    index
        .checked_sub(1)
        .and_then(|i| found.get(i))
        .is_some_and(|span| at < span.end)
}

/// The dollar span that opens at `at`, as micromark tries it.
fn attempt(text: &str, at: usize) -> Option<Found> {
    let display = text.as_bytes().get(at + 1) == Some(&b'$');
    let open = if display { at + 2 } else { at + 1 };
    let first = text.get(open..)?.chars().next()?;
    if first == '$' || (!display && first.is_whitespace()) {
        return None;
    }
    let close = body_end(text, open)?;
    let end = closer_end(text, close, display)?;
    let after = text.get(end..).and_then(|rest| rest.chars().next());
    let source = text.get(at..end)?;
    let formula = read(source, text.get(open..close)?, display, after);
    Some(Found {
        start: at,
        end,
        formula,
    })
}

/// The end of the closer at `close`: display math needs `$$`; inline math
/// needs no whitespace before its `$` and no digit after it.
fn closer_end(text: &str, close: usize, display: bool) -> Option<usize> {
    if display {
        return (text.as_bytes().get(close + 1) == Some(&b'$')).then_some(close + 2);
    }
    let last = text.get(..close)?.chars().next_back();
    let after = text.get(close + 1..).and_then(|rest| rest.chars().next());
    let refused =
        last.is_some_and(char::is_whitespace) || after.is_some_and(|c| c.is_ascii_digit());
    (!refused).then_some(close + 1)
}

/// The offset of the dollar that ends a body starting at `at`: code spans and escapes hide theirs.
fn body_end(text: &str, mut at: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    loop {
        match *bytes.get(at)? {
            b'$' => return Some(at),
            b'\\' if bytes.get(at + 1).is_some_and(u8::is_ascii_punctuation) => at += 2,
            b'`' => at = code_span_end(text, at).unwrap_or(at + run(bytes, at)),
            _ => at += 1,
        }
    }
}

/// The ranges of a math-off paragraph parse whose dollars no math opener sees:
/// autolinks and literal autolinks, raw HTML, footnote calls, and a link's
/// destination or reference.
pub(super) fn hidden(paragraph: Node<'_>, text: &str) -> Vec<Hidden> {
    let starts: Vec<usize> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    hidden_by(paragraph, text, |node| span(node, &starts))
}

/// [`hidden`] for nodes whose range in `text` `range` gives.
pub(super) fn hidden_by<'a>(
    leaf: Node<'a>,
    text: &str,
    range: impl Fn(Node<'a>) -> Option<(usize, usize)>,
) -> Vec<Hidden> {
    let mut ranges: Vec<Hidden> = leaf
        .descendants()
        .filter(|node| {
            matches!(
                node.data.borrow().value,
                NodeValue::HtmlInline(_)
                    | NodeValue::FootnoteReference(_)
                    | NodeValue::Link(_)
                    | NodeValue::Image(_)
            )
        })
        .filter_map(|node| {
            let (opener, end) = range(node)?;
            let start = match &node.data.borrow().value {
                NodeValue::HtmlInline(_) | NodeValue::FootnoteReference(_) => opener,
                NodeValue::Link(_) if !text.get(opener..)?.starts_with('[') => opener,
                NodeValue::Link(_) => label_end(text, opener + 1)?,
                NodeValue::Image(_) => label_end(text, opener + 2)?,
                _ => return None,
            };
            Some(Hidden { opener, start, end })
        })
        .collect();
    ranges.sort_unstable_by_key(|range| range.start);
    ranges
}

/// The `]` that closes a link label whose text starts at `at`.
fn label_end(text: &str, mut at: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    loop {
        match *bytes.get(at)? {
            b'\\' if bytes.get(at + 1).is_some_and(u8::is_ascii_punctuation) => at += 2,
            b'`' => at = code_span_end(text, at).unwrap_or(at + run(bytes, at)),
            b'[' => {
                depth += 1;
                at += 1;
            }
            b']' if depth == 0 => return Some(at),
            b']' => {
                depth -= 1;
                at += 1;
            }
            _ => at += 1,
        }
    }
}

/// The inline text of a paragraph or heading as the inline reader sees it:
/// container prefixes of its later lines removed, a heading's marks left out.
pub(super) struct LeafText {
    pub(super) text: String,
    /// Per line: the document offset of its first byte, of its first kept
    /// byte, and the offset of that byte in `text`.
    lines: Vec<(usize, usize, usize)>,
}

impl LeafText {
    pub(super) fn new(leaf: Node<'_>, document: &str, starts: &[usize]) -> Option<Self> {
        let (start, end) = span(leaf, starts)?;
        let raw = document.get(start..end.min(document.len()))?;
        let (start, raw) = match &leaf.data.borrow().value {
            NodeValue::Paragraph => (start, raw),
            NodeValue::Heading(heading) if heading.setext => (start, raw.get(..raw.rfind('\n')?)?),
            NodeValue::Heading(_) => {
                let content = atx_content(raw);
                let offset = content.as_ptr() as usize - raw.as_ptr() as usize;
                (start + offset, content)
            }
            _ => return None,
        };
        let containers = containers(leaf);
        let mut text = String::with_capacity(raw.len());
        let mut lines = Vec::new();
        let mut offset = start;
        for (index, line) in raw.split('\n').enumerate() {
            let kept = if index == 0 {
                line
            } else {
                text.push('\n');
                strip_line(line, &containers)
            };
            lines.push((offset, offset + line.len() - kept.len(), text.len()));
            text.push_str(kept);
            offset += line.len() + 1;
        }
        Some(Self { text, lines })
    }

    /// The offset in `text` of a document offset.
    pub(super) fn to_text(&self, offset: usize) -> Option<usize> {
        let line = self
            .lines
            .partition_point(|line| line.1 <= offset)
            .checked_sub(1)?;
        let &(_, from, at) = self.lines.get(line)?;
        Some(at + offset.checked_sub(from)?)
    }

    /// The document offset of an offset in `text`.
    pub(super) fn to_document(&self, offset: usize) -> Option<usize> {
        let line = self
            .lines
            .partition_point(|line| line.2 <= offset)
            .checked_sub(1)?;
        let &(_, from, at) = self.lines.get(line)?;
        Some(from + offset - at)
    }

    /// The container prefixes of the later lines, as document ranges.
    pub(super) fn prefixes(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.lines
            .iter()
            .skip(1)
            .map(|&(start, kept, _)| (start, kept))
    }

    /// The range of `node` in this text.
    pub(super) fn range(&self, node: Node<'_>, starts: &[usize]) -> Option<(usize, usize)> {
        let (start, end) = span(node, starts)?;
        Some((self.to_text(start)?, self.to_text(end.checked_sub(1)?)? + 1))
    }
}

/// The content of an ATX heading line: no opening marks, no closing sequence.
fn atx_content(line: &str) -> &str {
    let blank = |c: char| c == ' ' || c == '\t';
    let content = line.trim_start_matches(blank).trim_start_matches('#');
    let content = content.trim_start_matches(blank).trim_end_matches(blank);
    let closed = content.trim_end_matches('#');
    if closed.is_empty() {
        return closed;
    }
    if closed.ends_with(blank) {
        closed.trim_end_matches(blank)
    } else {
        content
    }
}
