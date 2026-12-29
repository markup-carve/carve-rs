//! The attribute block grammar (C2-I-028 to C2-I-042, `attribute-block.json`),
//! shared by attribute lines, marker attributes, cell prefixes and inline hosts.

use crate::ast::owned::Attrs;
use crate::hash::AddrSet;

/// One parsed brace block.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AttrBlock {
    pub attrs: Attrs,
    /// The language part (C2-I-029 `:tag`), last one written wins.
    pub lang: Option<String>,
    /// The block holds no part (`{}` or braces around spaces, C2-I-040).
    pub empty: bool,
}

impl AttrBlock {
    /// Merges a later glued block (C2-I-039).
    pub fn merge(&mut self, later: Self) {
        self.append(later);
        self.attrs.fold_keys();
    }

    /// [`AttrBlock::merge`] without the fold of the keys, for a run of blocks that ends in one
    /// `attrs.fold_keys()`.
    pub(crate) fn append(&mut self, later: Self) {
        self.attrs.append(later.attrs);
        if later.lang.is_some() {
            self.lang = later.lang;
        }
        self.empty = self.empty && later.empty;
    }
}

pub(crate) const fn name_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

/// Parses a brace block at byte `at` of `s` (which must hold `{` there).
/// Returns the block and the offset behind its `}`. A block never crosses a
/// line break (C2-I-028).
#[must_use]
pub fn parse_block(s: &str, at: usize) -> Option<(AttrBlock, usize)> {
    parse_block_while(s, at, |_| true)
}

/// [`parse_block`] that gives up where `go_on` refuses the end of a part.
fn parse_block_while(
    s: &str,
    at: usize,
    mut go_on: impl FnMut(usize) -> bool,
) -> Option<(AttrBlock, usize)> {
    let b = s.as_bytes();
    if b.get(at) != Some(&b'{') {
        return None;
    }
    let mut i = at + 1;
    let mut block = AttrBlock::default();
    let mut parts = 0usize;
    loop {
        let before = i;
        while b.get(i) == Some(&b' ') {
            i += 1;
        }
        match b.get(i) {
            Some(b'}') => {
                block.empty = parts == 0;
                crate::ast::owned::merge_keys_ordered(&mut block.attrs.key_values);
                return Some((block, i + 1));
            }
            None | Some(b'\n') => return None,
            _ => {}
        }
        if parts > 0 && before == i {
            return None;
        }
        i = parse_part(s, i, &mut block)?;
        if !go_on(i) {
            return None;
        }
        parts += 1;
    }
}

/// A part of an attribute block that gives a key a value, and its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyPart {
    pub key: String,
    pub value: String,
    pub at: std::ops::Range<usize>,
}

/// The key parts of the block at byte `at` of `s`, which [`parse_block`] accepts.
pub(crate) fn key_parts(s: &str, at: usize) -> Vec<KeyPart> {
    key_parts_from(s, at + 1).0
}

/// The key parts from byte `from` of `s` up to the first part that is none, and the end of the block where they
/// reach its closing brace.
pub(crate) fn key_parts_from(s: &str, from: usize) -> (Vec<KeyPart>, Option<usize>) {
    let b = s.as_bytes();
    let mut parts = Vec::new();
    let mut from = run(b, from, |c| c == b' ');
    while b.get(from).is_some_and(|c| *c != b'}') {
        let mut part = AttrBlock::default();
        let Some(end) = parse_part(s, from, &mut part) else {
            return (parts, None);
        };
        let written = part.attrs.key_values.pop();
        parts.extend(written.map(|(key, value)| KeyPart {
            key,
            value,
            at: from..end,
        }));
        from = run(b, end, |c| c == b' ');
    }
    (parts, (from < b.len()).then_some(from + 1))
}

/// C2-B-182: the length of the alignment marks behind the brace at `at` that starts a cell prefix: a horizontal mark
/// with an optional vertical one, or `?` before a vertical one.
pub(crate) fn cell_marks(b: &[u8], at: usize) -> usize {
    let vertical = usize::from(matches!(b.get(at + 2), Some(b'^' | b'~' | b'v')));
    match b.get(at + 1) {
        Some(b'<' | b'>' | b'~') => 1 + vertical,
        Some(b'?') if vertical == 1 => 2,
        _ => 0,
    }
}

/// `parse_block` with a memo that keeps a scan of one text linear: a failed
/// block whose first part is `key=value` fails behind the end of that
/// unquoted run, so every block that starts inside the run and ends its
/// first value there fails too (`{k={k={k=...`). A block whose value starts
/// at the end of the run is read in full (`{v={k="a"}`). What follows a part
/// does not depend on the parts before it, so a block fails too at the end of
/// a part that a failed block reached (`{k=a k={k=a k=...`).
#[derive(Debug, Default)]
pub(crate) struct BlockMemo {
    /// An unquoted value run behind which attribute blocks fail.
    failed: Option<(usize, usize)>,
    /// The ends of the parts of failed blocks.
    failed_parts: AddrSet<usize>,
    /// The ends of the parts of the block that is read.
    parts: Vec<usize>,
}

impl BlockMemo {
    pub(crate) fn parse(&mut self, s: &str, at: usize) -> Option<(AttrBlock, usize)> {
        let b = s.as_bytes();
        // Most braces start no block; they leave the memo as it is.
        let first = *b.get(run(b, at + 1, |c| c == b' '))?;
        if !starts_part(first) && first != b'}' {
            return None;
        }
        let value = key_eq(b, at).map(|eq| eq + 1);
        if let (Some((start, end)), Some(value)) = (self.failed, value)
            && at >= start
            && value < end
        {
            return None;
        }
        self.parts.clear();
        let block = parse_block_while(s, at, |end| {
            self.parts.push(end);
            !self.failed_parts.contains(&end)
        });
        if block.is_none() {
            self.failed_parts.extend(self.parts.drain(..));
            if let Some(value) = value {
                let end = run(b, value, unquoted_char);
                if end > value {
                    self.failed = Some((value, end));
                }
            }
        }
        block
    }
}

/// The `=` of a first part `key=` of the brace block at `i`.
fn key_eq(b: &[u8], i: usize) -> Option<usize> {
    let start = run(b, i + 1, |c| c == b' ');
    let first = *b.get(start)?;
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return None;
    }
    let end = run(b, start + 1, name_char);
    (b.get(end) == Some(&b'=')).then_some(end)
}

const fn unquoted_char(c: u8) -> bool {
    !matches!(
        c,
        b' ' | b'\t' | b'"' | b'\'' | b'\\' | b'|' | b'}' | b'\n'
    )
}

/// Whether [`parse_part`] may read a part from this byte on.
const fn starts_part(c: u8) -> bool {
    matches!(c, b'#' | b'.' | b':' | b'_') || c.is_ascii_alphabetic()
}

fn parse_part(s: &str, i: usize, block: &mut AttrBlock) -> Option<usize> {
    let b = s.as_bytes();
    match b.get(i)? {
        b'#' => {
            let end = run(b, i + 1, name_char);
            let name = s.get(i + 1..end).filter(|_| end > i + 1)?;
            block.attrs.id = Some(name.to_string());
            Some(end)
        }
        b'.' => {
            let end = run(b, i + 1, name_char);
            let name = s.get(i + 1..end).filter(|_| end > i + 1)?;
            block.attrs.classes.push(name.to_string());
            Some(end)
        }
        b':' => {
            let end = run(b, i + 1, |c| c.is_ascii_alphanumeric() || c == b'-');
            let tag = s.get(i + 1..end)?;
            let ok = tag.is_empty()
                || (!tag.starts_with('-') && !tag.ends_with('-') && !tag.contains("--"));
            ok.then(|| {
                block.lang = Some(tag.to_string());
                end
            })
        }
        _ => parse_key(s, i, block),
    }
}

fn run(b: &[u8], mut i: usize, f: impl Fn(u8) -> bool) -> usize {
    while b.get(i).is_some_and(|&c| f(c)) {
        i += 1;
    }
    i
}

fn parse_key(s: &str, i: usize, block: &mut AttrBlock) -> Option<usize> {
    let b = s.as_bytes();
    let first = *b.get(i)?;
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return None;
    }
    let end = run(b, i + 1, name_char);
    let key = s.get(i..end)?;
    if b.get(end) != Some(&b'=') {
        // C2-I-031: a bare key does not start with `_`.
        if first == b'_' {
            return None;
        }
        add_key(block, key, String::new());
        return Some(end);
    }
    let (value, after) = parse_value(s, end + 1)?;
    add_key(block, key, value);
    Some(after)
}

fn parse_value(s: &str, i: usize) -> Option<(String, usize)> {
    let b = s.as_bytes();
    let q = *b.get(i)?;
    if matches!(q, b'"' | b'\'') {
        quoted_value(s, i, q)
    } else {
        let end = run(b, i, unquoted_char);
        Some((s.get(i..end).filter(|_| end > i)?.to_string(), end))
    }
}

fn quoted_value(s: &str, i: usize, q: u8) -> Option<(String, usize)> {
    {
        {
            let mut out = String::new();
            let mut j = i + 1;
            loop {
                let c = s.get(j..)?.chars().next()?;
                match c {
                    '\n' => return None,
                    '\\' => {
                        let next = s.get(j + 1..)?.chars().next()?;
                        if next == '\n' {
                            return None;
                        }
                        if !next.is_ascii_punctuation() {
                            out.push('\\');
                        }
                        out.push(next);
                        j += 1 + next.len_utf8();
                    }
                    c if c as u32 == u32::from(q) => return Some((out, j + 1)),
                    c => {
                        out.push(c);
                        j += c.len_utf8();
                    }
                }
            }
        }
    }
}

/// C2-I-042: `id` and `class` keys fold, any ASCII case; other keys merge by
/// name without case, the later value at the first place (C2-A-035).
fn add_key(block: &mut AttrBlock, key: &str, value: String) {
    if key.eq_ignore_ascii_case("id") {
        block.attrs.id = Some(value);
    } else if key.eq_ignore_ascii_case("class") {
        block.attrs.classes.extend(
            value
                .split([' ', '\t'])
                .filter(|c| !c.is_empty())
                .map(String::from),
        );
    } else {
        // Merged by name once the block is read (`dedupe_keys`).
        block.attrs.key_values.push((key.to_string(), value));
    }
}

/// Parses a run of glued brace blocks at `at`. Returns the merged block, the
/// end of the run. An empty block stops the run outside a bracket span.
#[must_use]
pub fn parse_glued(s: &str, at: usize) -> Option<(AttrBlock, usize)> {
    let (mut block, mut end) = parse_block(s, at)?;
    if block.empty {
        return Some((block, end));
    }
    let first_end = end;
    while let Some((next, e)) = parse_block(s, end) {
        if next.empty {
            break;
        }
        // Preserve source order and fold the keys once for the whole run.
        if next.lang.is_some() {
            block.lang = next.lang;
        }
        if next.attrs.id.is_some() {
            block.attrs.id = next.attrs.id;
        }
        block.attrs.classes.extend(next.attrs.classes);
        block.attrs.key_values.extend(next.attrs.key_values);
        end = e;
    }
    if end != first_end {
        crate::ast::owned::merge_keys_ordered(&mut block.attrs.key_values);
    }
    Some((block, end))
}

#[cfg(test)]
mod tests {
    use super::{BlockMemo, parse_block};

    /// Every text of up to four of these parts behind a brace, read from each brace in turn with one memo.
    #[test]
    fn a_memo_reads_each_block_as_without_one() {
        const PARTS: [&str; 16] = [
            "{", "}", " ", "\t", "\n", ".a", "#b", ":de", "_x", "_x=1", "k=", "k=v", "\"q\"", "é", "^", "1",
        ];
        for number in 0..PARTS.len().pow(4) {
            let mut text = String::from("{");
            let mut rest = number;
            while rest > 0 {
                text.extend(PARTS.get(rest % PARTS.len()).copied());
                rest /= PARTS.len();
            }
            if number % 7 == 0 {
                text = text.repeat(2);
            }
            let mut memo = BlockMemo::default();
            for (at, _) in text.match_indices('{') {
                assert_eq!(memo.parse(&text, at), parse_block(&text, at), "{text:?} at {at}");
            }
        }
    }
}
