//! The 0.1 Markdown dialect switches beside `math` (carve#7193, carve-js `md-dialect.ts`).
use super::Sink;
use comrak::nodes::Node;
use std::borrow::Cow;
use std::collections::HashMap;

pub(crate) mod attach;
pub(crate) mod attrs;
pub(super) mod carriers;
pub(super) mod fences;
mod lazy_lines;
mod note_openers;
pub(super) mod pairs;

/// The read switches a document imported for its parts (the unused notes) inherits.
#[derive(Clone, Copy)]
pub(crate) struct Reading {
    pub(super) math: bool,
    pub(super) dialect: crate::api::MarkdownDialect,
}

impl Sink {
    pub(crate) fn reading(&self) -> Reading {
        Reading {
            math: self.math == super::Math::On,
            dialect: self.dialect,
        }
    }

    /// `abbreviations` defaults to on for GFM and off for Markdown.
    pub(crate) fn abbreviations_on(&self) -> bool {
        self.dialect.abbreviations.reads(self.gfm)
    }
}

/// The input with its fence lines masked, when `fencedDivs` is on and it has any.
pub(super) fn mask_fences<'t>(
    input: Cow<'t, str>,
    options: &mut comrak::Options<'_>,
    sink: &Sink,
) -> (Cow<'t, str>, Option<fences::Fences>) {
    if !sink.dialect.fenced_divs {
        return (input, None);
    }
    options.extension.block_directive = false;
    match fences::Fences::mask(&input, options, &sink.marker) {
        Some((masked, found)) => (Cow::Owned(masked), Some(found)),
        None => (input, None),
    }
}

/// The dialect passes over comrak's tree, in the order micromark reads the constructs.
pub(super) fn read<'a>(
    arena: &'a comrak::Arena<'a>,
    root: Node<'a>,
    read: &str,
    sink: &mut Sink,
    fences: Option<&mut fences::Fences>,
) {
    if let Some(fences) = fences {
        fences.group(arena, root);
    }
    let mut plain = HashMap::new();
    if sink.dialect.carries() {
        let mut carriers = carriers::Carriers {
            notes: sink.dialect.inline_footnotes,
            attributes: sink.dialect.attributes,
            cache: &mut sink.attribute_cache,
            plain: HashMap::new(),
        };
        carriers.rewrite(arena, root, read);
        plain = carriers.plain;
    }
    if sink.dialect.highlight || sink.dialect.superscript {
        pairs::Pairs {
            highlight: sink.dialect.highlight,
            superscript: sink.dialect.superscript,
        }
        .rewrite(arena, root, read, &plain);
    }
}

fn line_starts(text: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(text.match_indices('\n').map(|(at, _)| at + 1))
        .collect()
}

/// The source text comrak read for a one-line inline node, when its position holds.
fn source_of<'t>(node: Node<'_>, read: &'t str, starts: &[usize]) -> Option<&'t str> {
    let pos = node.data.borrow().sourcepos;
    if pos.start.line != pos.end.line || pos.start.line == 0 || pos.start.column == 0 {
        return None;
    }
    let line = *starts.get(pos.start.line - 1)?;
    let mut start = line + pos.start.column - 1;
    // A coalesced escape at the start keeps the position of its character, not of its backslash.
    if start > 0
        && read.as_bytes().get(start - 1) == Some(&b'\\')
        && read
            .as_bytes()
            .get(start)
            .is_some_and(u8::is_ascii_punctuation)
    {
        start -= 1;
    }
    // The end column is a byte of the last character, not always its first one.
    let last = line + pos.end.column - 1;
    let end = (last + 1..=read.len()).find(|&end| read.is_char_boundary(end))?;
    read.get(start..end)
}

/// A character reference at the start of `text`, by its length.
fn reference_len(text: &str) -> Option<usize> {
    let body = text.strip_prefix('&')?;
    // A reference name is at most 32 bytes, so the search stops there.
    let end = body.bytes().take(34).position(|b| b == b';')?;
    let name = &body[..end];
    let numeric = name.strip_prefix('#').is_some_and(|n| {
        n.strip_prefix(['x', 'X']).map_or_else(
            || (1..=7).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()),
            |hex| (1..=6).contains(&hex.len()) && hex.bytes().all(|b| b.is_ascii_hexdigit()),
        )
    });
    let named = (2..=32).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name.bytes().all(|b| b.is_ascii_alphanumeric());
    (numeric || named).then_some(end + 2)
}

/// What a run of a text value was in the source.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Run {
    /// micromark's data token.
    Plain,
    /// A backslash escape: its own token.
    Escape,
    /// A character reference: its own token.
    Reference,
}

/// The runs of a text value, as `(start, end, run)`. Without a usable source the value is one
/// plain run.
fn data_runs(value: &str, source: Option<&str>) -> Vec<(usize, usize, Run)> {
    let whole = vec![(0, value.len(), Run::Plain)];
    let Some(source) = source.filter(|s| *s != value) else {
        return whole;
    };
    let mut runs = Vec::new();
    let (mut i, mut j, mut from) = (0, 0, 0);
    let cut = |runs: &mut Vec<_>, from: &mut usize, at: usize, end: usize, run: Run| {
        if *from < at {
            runs.push((*from, at, Run::Plain));
        }
        runs.push((at, end, run));
        *from = end;
    };
    while i < source.len() {
        let rest = &source[i..];
        if let Some(ch) = rest
            .strip_prefix('\\')
            .and_then(|after| after.chars().next())
            .filter(char::is_ascii_punctuation)
            && value[j..].starts_with(ch)
        {
            cut(&mut runs, &mut from, j, j + 1, Run::Escape);
            (i, j) = (i + 2, j + 1);
            continue;
        }
        if let Some(len) = reference_len(rest)
            && !value[j..].starts_with(&rest[..len])
        {
            let after = source[i + len..].chars().next();
            let Some(width) = value[j..]
                .char_indices()
                .skip(1)
                .map(|(at, _)| at)
                .chain(std::iter::once(value.len() - j))
                .take(2)
                .find(|&w| after.is_none_or(|a| value[j + w..].starts_with(a)))
            else {
                return whole;
            };
            cut(&mut runs, &mut from, j, j + width, Run::Reference);
            (i, j) = (i + len, j + width);
            continue;
        }
        let Some(ch) = rest.chars().next().filter(|&ch| value[j..].starts_with(ch)) else {
            return whole;
        };
        (i, j) = (i + ch.len_utf8(), j + ch.len_utf8());
    }
    if j != value.len() {
        return whole;
    }
    if from < j {
        runs.push((from, j, Run::Plain));
    }
    runs
}
