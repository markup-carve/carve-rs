//! The bounded C2-T-049 fixer for foreign code fence line options.
use crate::ast::owned::{Attrs, Document, Node};
use crate::fence_line_options::LineOptions;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Fences(BTreeMap<usize, (usize, Attrs)>);

impl Fences {
    pub(super) fn collect(document: &Document) -> Self {
        let mut fences = Self::default();
        for node in &document.children {
            fences.visit(node);
        }
        fences
    }

    fn visit(&mut self, node: &Node) {
        if let Node::CodeBlock(code) = node
            && let Some(pos) = &code.pos
            && pos.file.is_none()
        {
            let mut attrs = code.attrs.as_deref().cloned().unwrap_or_default();
            for (key, _) in &mut attrs.key_values {
                key.make_ascii_lowercase();
            }
            self.0
                .insert(pos.start_offset as usize, (pos.end_offset as usize, attrs));
        }
        node.for_each_child(&mut |child| self.visit(child));
    }

    fn containing(&self, offset: usize) -> Option<(usize, &Attrs)> {
        let (start, (end, attrs)) = self.0.range(..=offset).next_back()?;
        (*end > offset).then_some((*start, attrs))
    }
}

pub(super) fn candidate(
    source: &str,
    fences: &Fences,
    start: usize,
    end: usize,
) -> Option<((usize, usize), String)> {
    let options = LineOptions::parse(source.get(start..end)?)?;
    let line_start = source.get(..start)?.rfind('\n').map_or(0, |at| at + 1);
    let before = source.get(line_start..start)?;
    let prefix = opener_prefix(before)?;
    let suffix_start = suffix_start(source, line_start, start);
    let opener = source.get(line_start..suffix_start)?;
    let prior_end = line_start.saturating_sub(1);
    let prior_start = source.get(..prior_end)?.rfind('\n').map_or(0, |at| at + 1);
    let prior = source.get(prior_start..prior_end)?.trim_end_matches('\r');
    let prior_end = prior_start + prior.len();
    // A delimited table also has a fence, but is not a code block.
    let (block_start, attrs) = fences.containing(start)?;
    let parts = options.attributes(attrs);
    if parts.is_empty() {
        return Some(((suffix_start, end), String::new()));
    }
    if block_start < line_start {
        let close = attribute_close(source, block_start, line_start)?;
        let tail = source.get(close..suffix_start)?;
        return Some(((close, end), format!(" {}{tail}", parts.join(" "))));
    }
    AttributeInsertion {
        source,
        line_start,
        prior_end,
        prior,
        prefix,
        opener,
        end,
        parts,
    }
    .build()
}

// Comment-only lines can intervene, and the comment itself may contain braces.
fn attribute_close(source: &str, start: usize, end: usize) -> Option<usize> {
    let mut at = end;
    for line in source.get(start..end)?.split_inclusive('\n').rev() {
        at -= line.len();
        if let Some((prefix, _)) = line.split_once('{')
            && !prefix.contains("%%")
        {
            return Some(at + line.rfind('}')?);
        }
    }
    None
}

struct AttributeInsertion<'a> {
    source: &'a str,
    line_start: usize,
    prior_end: usize,
    prior: &'a str,
    prefix: &'a str,
    opener: &'a str,
    end: usize,
    parts: Vec<String>,
}

impl AttributeInsertion<'_> {
    fn build(self) -> Option<((usize, usize), String)> {
        let br = line_break(self.source, self.end);
        let separator = if self.prefix.is_empty() && !self.prior.is_empty() {
            self.source.get(self.prior_end..self.line_start)?
        } else {
            ""
        };
        let continuation =
            list_continuation(self.prefix).unwrap_or_else(|| self.prefix.to_string());
        let opener = format!("{continuation}{}", self.opener.get(self.prefix.len()..)?);
        Some((
            (self.line_start, self.end),
            format!(
                "{separator}{}{{{}}}{br}{opener}",
                self.prefix,
                self.parts.join(" ")
            ),
        ))
    }
}

fn opener_prefix(before: &str) -> Option<&str> {
    let fence = before.find("```").or_else(|| before.find("~~~"))?;
    let prefix = before.get(..fence)?;
    let rest = before.get(fence..)?.trim_end();
    let run = rest
        .bytes()
        .take_while(|b| *b == rest.as_bytes()[0])
        .count();
    let info = rest.get(run..)?.trim_start();
    let language_end = info.find(char::is_whitespace).unwrap_or(info.len());
    let language = info.get(..language_end)?;
    if language.is_empty()
        || !language
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_+.-".contains(&b))
        || !valid_title_and_label(info.get(language_end..)?.trim())
    {
        return None;
    }
    Some(prefix)
}

fn valid_title_and_label(mut tail: &str) -> bool {
    if let Some(title) = tail.strip_prefix('"') {
        let Some(close) = title.find('"') else {
            return false;
        };
        tail = title.get(close + 1..).unwrap_or_default().trim();
    }
    if let Some(label) = tail.strip_prefix('[') {
        let Some(close) = label.find(']') else {
            return false;
        };
        tail = label.get(close + 1..).unwrap_or_default().trim();
    }
    tail.is_empty()
}

fn suffix_start(source: &str, line_start: usize, mut start: usize) -> usize {
    while start > line_start
        && source
            .as_bytes()
            .get(start - 1)
            .is_some_and(|b| b" \t".contains(b))
    {
        start -= 1;
    }
    start
}

fn line_break(source: &str, end: usize) -> &'static str {
    let tail = source.get(end..).unwrap_or_default();
    if tail
        .find('\n')
        .is_some_and(|at| at > 0 && tail.as_bytes()[at - 1] == b'\r')
    {
        "\r\n"
    } else {
        "\n"
    }
}

fn list_continuation(prefix: &str) -> Option<String> {
    let bytes = prefix.as_bytes();
    let mut out = String::new();
    let mut at = 0;
    let mut changed = false;
    while at < bytes.len() {
        if bytes[at] == b'>' && bytes.get(at + 1) == Some(&b' ') {
            out.push_str("> ");
            at += 2;
        } else if b"-+*.".contains(&bytes[at]) && bytes.get(at + 1) == Some(&b' ') {
            out.push_str("  ");
            changed = true;
            at += 2;
        } else if let Some(end) = ordered_marker_end(bytes, at) {
            out.push_str(&" ".repeat(end - at));
            changed = true;
            at = end;
        } else if bytes[at] == b' ' {
            out.push(' ');
            at += 1;
        } else {
            return None;
        }
    }
    changed.then_some(out)
}

fn ordered_marker_end(bytes: &[u8], at: usize) -> Option<usize> {
    let first = *bytes.get(at)?;
    if !first.is_ascii_digit() && !first.is_ascii_alphabetic() {
        return None;
    }
    let run = bytes[at..]
        .iter()
        .take_while(|b| {
            if first.is_ascii_digit() {
                b.is_ascii_digit()
            } else {
                b.is_ascii_alphabetic()
            }
        })
        .count();
    let end = at + run;
    (bytes.get(end).is_some_and(|b| b".)".contains(b)) && bytes.get(end + 1) == Some(&b' '))
        .then_some(end + 2)
}
