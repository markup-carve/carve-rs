//! Opt-in dollar math with the 0.1 rules (carve#7155), ported from carve-js
//! `import/src/gfm-dollar-math.ts`. Comrak pairs the dollars; the formula is
//! read again from the source, where the container prefixes are the only
//! thing a line loses, and checked against the 0.1 rules.

use comrak::nodes::{Node, NodeValue};

/// What a comrak math span becomes.
pub(super) enum Formula {
    Math {
        display: bool,
        value: String,
    },
    /// The 0.1 rules read the span as text.
    Text(String),
}

/// The formula of `node`, read from `text` with its 1-based line `starts`.
pub(super) fn formula(node: Node<'_>, text: &str, starts: &[usize]) -> Option<Formula> {
    let (start, end) = span(node, starts)?;
    let raw = text.get(start..end)?;
    let source = without_prefixes(raw, node);
    let display = matches!(&node.data.borrow().value, NodeValue::Math(math) if math.display_math);
    if closer(text.get(start..block_end(node, text, starts)?)?, display) != Some(end - start) {
        return Some(Formula::Text(source));
    }
    let mark = if display { 2 } else { 1 };
    let body = source.get(mark..source.len().checked_sub(mark)?)?;
    let after = text.get(end..).and_then(|rest| rest.chars().next());
    Some(read(&source, body, display, after))
}

/// The byte range of `node` in its text.
fn span(node: Node<'_>, starts: &[usize]) -> Option<(usize, usize)> {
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

/// The end offset of the block holding `node`.
fn block_end(node: Node<'_>, text: &str, starts: &[usize]) -> Option<usize> {
    let block = node
        .ancestors()
        .find(|n| n.data.borrow().value.block())
        .map(|n| n.data.borrow().sourcepos)?;
    let end = starts
        .get(block.end.line.checked_sub(1)?)?
        .checked_add(block.end.column)?;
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

/// `raw` with the container prefixes of each line after the first removed.
fn without_prefixes(raw: &str, node: Node<'_>) -> String {
    if !raw.contains('\n') {
        return raw.to_owned();
    }
    let containers = containers(node);
    let mut lines = raw.split('\n');
    let mut out = lines.next().unwrap_or_default().to_owned();
    for line in lines {
        out.push('\n');
        out.push_str(strip_line(line, &containers));
    }
    out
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
                line = &line[indent.min(*width)..];
            }
        }
    }
    line
}
