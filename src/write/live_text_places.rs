//! Where a construct that the parse gave takes the backslash that turns it back into text.

use super::{Construct, Part, Range, verbatim_key};
use crate::ast::owned::Attrs;
use crate::attr::BlockMemo;
use memchr::memchr_iter;
use std::collections::{BTreeSet, HashMap, HashSet};

type Places = HashMap<String, Vec<usize>>;

struct AttributeBlock {
    at: usize,
    end: usize,
    keys: Vec<String>,
}

fn block_keys(attrs: &Attrs, lang: Option<&str>) -> Vec<String> {
    let id = attrs.id.iter().map(|id| format!("#{id}"));
    let classes = attrs.classes.iter().map(|name| format!(".{name}"));
    let values = attrs
        .key_values
        .iter()
        .map(|(key, value)| verbatim_key(&format!("{key}="), value));
    let lang = lang.map(|lang| format!(":{lang}"));
    id.chain(classes).chain(values).chain(lang).collect()
}

fn attribute_blocks(source: &str, (from, to): Range) -> Vec<AttributeBlock> {
    let part = source.get(..to).unwrap_or(source);
    let mut memo = BlockMemo::default();
    let mut blocks: Vec<AttributeBlock> = Vec::new();
    let braces = memchr_iter(b'{', part.as_bytes().get(from..).unwrap_or_default());
    for at in braces.map(|at| from + at) {
        if blocks.last().is_some_and(|last| at < last.end) {
            continue;
        }
        if let Some((block, end)) = memo.parse(part, at) {
            let keys = block_keys(&block.attrs, block.lang.as_deref());
            blocks.push(AttributeBlock { at, end, keys });
        }
    }
    blocks
}

/// What a text can read as: the keys of a construct, and where they stand.
pub(super) struct SpelledKeys {
    pub(super) keys: Vec<String>,
    pub(super) at: usize,
    pub(super) end: usize,
}

/// The attributes, raw formats and targets that `text` can read as, in the order of the text.
pub(super) fn spelled_keys(text: &str) -> Vec<SpelledKeys> {
    let blocks = attribute_blocks(text, (0, text.len()));
    let blocks = blocks.into_iter().map(|block| SpelledKeys {
        keys: block.keys,
        at: block.at,
        end: block.end,
    });
    let formats = names_behind(text, &["`=", "{="], &['}']).into_iter();
    let formats = formats.filter(|(_, format)| !format.is_empty());
    let formats = formats.map(|(at, format)| SpelledKeys {
        keys: vec![format!("raw {format}")],
        at,
        end: at + 2 + format.len(),
    });
    let targets = names_behind(text, &["](", "<"], &[')', '>']).into_iter();
    let targets = targets.map(|(at, target)| {
        let is_link = text.as_bytes().get(at) == Some(&b']');
        SpelledKeys {
            keys: vec![format!("target {target}"), format!("image {target}")],
            at,
            end: at + 1 + usize::from(is_link) + target.len(),
        }
    });
    let mut found: Vec<SpelledKeys> = blocks.chain(formats).chain(targets).collect();
    found.sort_by_key(|spelled| spelled.at);
    found
}

/// The place of each of `openers` in `text` and what stands behind it up to a blank or one of `ends`. The search goes on
/// behind each name, so a run of openers stays linear.
fn names_behind<'t>(text: &'t str, openers: &[&str], ends: &[char]) -> Vec<(usize, &'t str)> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(rest) = text.as_bytes().get(at..).filter(|rest| !rest.is_empty()) {
        let Some(opener) = openers.iter().find(|o| rest.starts_with(o.as_bytes())) else {
            at += 1;
            continue;
        };
        let name = text.get(at + opener.len()..).unwrap_or_default();
        let name = name
            .split(|c: char| c.is_whitespace() || ends.contains(&c))
            .next()
            .unwrap_or_default();
        found.push((at, name));
        at += opener.len() + name.len();
    }
    found
}

/// The start and the length of each backtick run.
pub(super) fn backtick_runs(text: &str) -> Vec<Range> {
    let mut runs: Vec<Range> = Vec::new();
    for at in memchr_iter(b'`', text.as_bytes()) {
        match runs.last_mut() {
            Some((start, length)) if *start + *length == at => *length += 1,
            _ => runs.push((at, 1)),
        }
    }
    runs
}

/// The ranges of `source` outside its code spans, each with the content of the span before it.
fn open_ranges(source: &str, (start, end): Range) -> Vec<(Range, Option<&str>)> {
    let runs = backtick_runs(source.get(start..end).unwrap_or_default());
    let mut closers = vec![None; runs.len()];
    let mut next_of_length = HashMap::new();
    for (at, (_, length)) in runs.iter().enumerate().rev() {
        if let Some(closer) = closers.get_mut(at) {
            *closer = next_of_length.insert(*length, at);
        }
    }
    let (mut ranges, mut from, mut code, mut skipped) = (Vec::new(), start, None, 0);
    for (at, &(open, length)) in runs.iter().enumerate() {
        let open = start + open;
        let is_escaped = open > 0 && source.as_bytes().get(open - 1) == Some(&b'\\');
        let closer = closers
            .get(at)
            .copied()
            .flatten()
            .filter(|_| at >= skipped && !is_escaped);
        let Some((closer, &(close, _))) = closer.and_then(|at| Some((at, runs.get(at)?))) else {
            continue;
        };
        ranges.push(((from, open), code));
        code = source.get(open + length..start + close);
        from = start + close + length;
        skipped = closer + 1;
    }
    ranges.push(((from, end), code));
    ranges
}

/// Where each attribute of a host stands: in the blocks at its end, else in the first block that holds it (an attribute
/// line).
fn attribute_places(source: &str, range: Range) -> Places {
    let mut places = Places::new();
    let blocks = attribute_blocks(source, range);
    let mut from = range.1;
    for block in blocks.iter().rev() {
        if block.end != from {
            break;
        }
        for key in &block.keys {
            places.entry(key.clone()).or_default().push(block.at);
        }
        from = block.at;
    }
    for block in blocks.iter().take_while(|block| block.at < from) {
        for key in &block.keys {
            // What starts a block is its own; the block at its end belongs to its last inline node.
            if block.at == range.0 || !places.contains_key(key) {
                places.insert(key.clone(), vec![block.at]);
            }
        }
    }
    places
}

/// The part of a target that tells it from another one, so that a run of openers stays linear.
fn key_start(target: &str) -> &str {
    target
        .char_indices()
        .nth(128)
        .and_then(|(end, _)| target.get(..end))
        .unwrap_or(target)
}

/// The key that `places_by_key` gives a construct with `key`.
fn row_key(key: &str) -> String {
    match key.split_once(' ') {
        Some((kind @ ("target" | "image"), target)) => format!("{kind} {}", key_start(target)),
        _ => key.to_owned(),
    }
}

/// Where the constructs of a range take a backslash, by their keys. A node of a joined row has no range of its own
/// (C2-A-158).
fn places_by_key(source: &str, range: Range) -> Places {
    let mut places = Places::new();
    let mut add = |key: String, at: usize| places.entry(key).or_default().push(at);
    for ((from, to), code) in open_ranges(source, range) {
        let open = source.get(from..to).unwrap_or_default();
        let format = open
            .strip_prefix("{=")
            .and_then(|rest| rest.split_once('}'));
        if let (Some(code), Some((format, _))) = (code, format) {
            let value = code.replace("\\|", "|");
            add(verbatim_key(&format!("raw {format}"), &value), from);
        }
        for AttributeBlock { at, keys, .. } in attribute_blocks(source, (from, to)) {
            for key in keys {
                add(key, at);
            }
        }
        for (at, _) in open.match_indices("](") {
            let target = key_start(open.get(at + 2..).unwrap_or_default());
            let target = target.split([')', ' ', '\n']).next().unwrap_or_default();
            add(format!("target {target}"), from + at);
            add(format!("image {target}"), from + at);
        }
    }
    places
}

/// The first character of the construct; an ordered marker takes the backslash at its delimiter.
fn opener_place(source: &str, (start, end): Range) -> Option<usize> {
    let bytes = source.as_bytes().get(start..end)?;
    let marker = bytes
        .iter()
        .take_while(|b| b.is_ascii_alphanumeric())
        .count();
    let is_place = match bytes.get(marker)? {
        b'.' | b')' => true,
        byte => marker == 0 && byte.is_ascii_punctuation(),
    };
    is_place.then_some(start + marker)
}

/// What takes the backslash in a link or an image: the opening bracket, the closing one where the opening one belongs to a
/// node of the tree, or the `!` of an image where the rest is a link of the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LinkMark {
    Open,
    Close,
    Bang,
}

/// Finds the places in one source.
pub(super) struct Finder<'s> {
    source: &'s str,
    mark: LinkMark,
    /// The brackets that end a copied source.
    copied_tails: &'s HashSet<String>,
    on_hosts: HashMap<Range, Places>,
    in_rows: HashMap<Range, Places>,
}

impl<'s> Finder<'s> {
    pub(super) fn new(source: &'s str, mark: LinkMark, copied_tails: &'s HashSet<String>) -> Self {
        Self {
            source,
            mark,
            copied_tails,
            on_hosts: HashMap::new(),
            in_rows: HashMap::new(),
        }
    }

    /// Where `construct`, which the tree holds `wanted` times, takes a backslash.
    pub(super) fn places(&mut self, construct: &Construct, wanted: usize) -> Vec<usize> {
        let Some(range) = construct.range else {
            return Vec::new();
        };
        let source = self.source;
        if !construct.own_range {
            let places = self
                .in_rows
                .entry(range)
                .or_insert_with(|| places_by_key(source, range));
            // One backslash each: many equal constructs of one row share their places.
            let places = places.remove(&row_key(&construct.key)).unwrap_or_default();
            return places.get(wanted..).unwrap_or_default().to_vec();
        }
        let place = match construct.part {
            Part::Attribute => {
                let places = self
                    .on_hosts
                    .entry(range)
                    .or_insert_with(|| attribute_places(source, range));
                let mut places = places.remove(&construct.key).unwrap_or_default();
                // The first of several in the source, which stands last here, can be the attribute of the tree: a next
                // round takes it if it is not.
                if wanted > 0 && places.len() > 1 {
                    places.pop();
                }
                return places;
            }
            Part::Raw => self.last_of(range, &["{="]),
            _ if construct.ty == "image" && self.mark == LinkMark::Bang => Some(range.0),
            _ if matches!(construct.ty.as_str(), "link" | "image") => self.bracket_place(range),
            _ => opener_place(source, range),
        };
        place.into_iter().collect()
    }

    fn bracket_place(&self, range: Range) -> Option<usize> {
        let close = self.last_of(range, &["](", "]["]);
        // The brackets of a copied source stay, so the one behind them takes the backslash.
        if let Some(close) = close
            && let Some(before) = self.source.get(range.0..=close)
            && let Some(tail) = before.rfind('[').and_then(|at| before.get(at..))
            && self.copied_tails.contains(tail)
        {
            return Some(close + 1);
        }
        if self.mark == LinkMark::Close {
            return close;
        }
        let part = self.source.get(range.0..range.1)?;
        part.find('[').map(|at| range.0 + at)
    }

    /// The last place in `range` where one of `marks` starts.
    fn last_of(&self, (start, end): Range, marks: &[&str]) -> Option<usize> {
        (start..end).rev().find(|&at| {
            let rest = self.source.as_bytes().get(at..).unwrap_or_default();
            marks.iter().any(|mark| rest.starts_with(mark.as_bytes()))
        })
    }
}

/// Each opener outside code in the paragraphs that hold `starts`.
pub(super) fn openers(source: &str, starts: BTreeSet<usize>) -> BTreeSet<usize> {
    let mut places = BTreeSet::new();
    let mut end = 0;
    for at in starts {
        if at < end {
            continue;
        }
        let before = source.get(end..at).unwrap_or_default();
        let start = end + before.rfind("\n\n").unwrap_or_default();
        let behind = source.get(at..).unwrap_or_default();
        end = behind.find("\n\n").map_or(source.len(), |next| at + next);
        for ((from, to), _) in open_ranges(source, (start, end)) {
            let bytes = source.as_bytes().get(from..to).unwrap_or_default();
            let mut is_escaped = false;
            for (offset, byte) in bytes.iter().enumerate() {
                if !is_escaped && matches!(byte, b'[' | b'{' | b'<') {
                    places.insert(from + offset);
                }
                is_escaped = !is_escaped && *byte == b'\\';
            }
        }
    }
    places
}

/// `source` with a backslash at each of `places`, or `None` where there are none.
pub(super) fn with_backslashes(source: &str, places: BTreeSet<usize>) -> Option<String> {
    if places.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(source.len() + places.len());
    let mut from = 0;
    for at in places {
        out.push_str(source.get(from..at)?);
        out.push('\\');
        from = at;
    }
    out.push_str(source.get(from..)?);
    Some(out)
}
