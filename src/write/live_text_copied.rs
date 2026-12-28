//! The sources of inline extensions and citations, which the writer copies. Where they stand in the written source, no
//! backslash goes into them: it would change what the tree holds.

use super::{Construct, Constructs, Origin, Range, ty};
use crate::view::V;
use crate::write::node::s;
use std::borrow::Cow;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

/// A source that the writer copies. Those of inline neighbors are one.
#[derive(Debug, Clone)]
pub(super) struct CopiedSource {
    pub(super) text: String,
    pub(super) is_inline: bool,
    /// Whether the write reports its node, whose fallback mostly stands there then.
    pub(super) is_lost: bool,
    /// How many letters of the tree stand up to its end.
    pub(super) end: usize,
}

/// An inline extension that is written from its children.
#[derive(Debug)]
pub(super) struct Core {
    name: String,
    /// The index of the next one above it.
    above: Option<usize>,
}

impl Core {
    pub(super) fn of(node: V<'_>, above: Option<usize>) -> Option<Self> {
        let is_core = ty(node) == "inline_extension" && node.get("source").is_none();
        let name = s(node, "name").filter(|_| is_core)?;
        Some(Self {
            name: name.to_string(),
            above,
        })
    }
}

/// A bracket group of a source, with the `:name` in front of it.
struct Group {
    start: usize,
    /// Its opening bracket.
    open: usize,
    end: usize,
}

/// The bracket groups of `source`, in the order of their closers. An escaped bracket is none.
fn groups(source: &str) -> Vec<Group> {
    let bytes = source.as_bytes();
    let mut open = Vec::new();
    let mut groups = Vec::new();
    let mut is_escaped = false;
    for (at, byte) in bytes.iter().enumerate() {
        match byte {
            _ if is_escaped => {}
            b'[' => open.push(at),
            b']' => groups.extend(open.pop().map(|open| Group {
                start: name_start(bytes, open),
                open,
                end: at + 1,
            })),
            _ => {}
        }
        is_escaped = !is_escaped && *byte == b'\\';
    }
    groups
}

/// Where the `:name` in front of the bracket at `open` starts, or `open` where there is none.
fn name_start(bytes: &[u8], open: usize) -> usize {
    let before = bytes.get(..open).unwrap_or_default();
    let is_name = |byte: &&u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.');
    let length = before.iter().rev().take_while(is_name).count();
    let colon = open.checked_sub(length + 1);
    colon
        .filter(|at| length > 0 && bytes.get(*at) == Some(&b':'))
        .unwrap_or(open)
}

/// `text` without what the lines and cells around it add: blanks and quote marks at a line end, and the backslash of a pipe.
fn plain(text: &str) -> Cow<'_, str> {
    if !text.contains('\n') && !text.contains("\\|") {
        return text.into();
    }
    let mut lines = text.split('\n');
    let mut plain = lines.next().unwrap_or_default().trim_end().to_string();
    for line in lines {
        plain.push('\n');
        plain.push_str(line.trim_start_matches([' ', '\t', '>']).trim_end());
    }
    plain.replace("\\|", "|").into()
}

/// How many bytes before each place of `text` stay in [`plain`] in any case. Equal texts have equally many.
fn solid_counts(text: &str) -> Vec<usize> {
    let mut count = 0;
    let mut counts = vec![0];
    counts.extend(text.bytes().map(|byte| {
        count += usize::from(!byte.is_ascii_whitespace() && !matches!(byte, b'>' | b'\\'));
        count
    }));
    counts
}

fn hash_of(key: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}

/// What the tree copies, and what else of it can have the same spelling.
#[derive(Debug, Default)]
pub(super) struct Copied {
    /// How often the copied sources hold each group.
    counts: HashMap<String, usize>,
    sizes: HashSet<usize>,
    /// How often the tree holds a core extension, by its name and the sum of what it holds.
    core: HashMap<(String, u64), usize>,
}

/// A group of a source that has the spelling of a copied one.
struct Found {
    key: String,
    start: usize,
    open: usize,
    end: usize,
}

impl Copied {
    /// `sources`, which the writer copies for the tree with the constructs `tree`.
    pub(super) fn of(sources: &[CopiedSource], tree: &Constructs) -> Self {
        let mut copied = Self::default();
        let sources: Vec<_> = sources.iter().filter(|source| source.is_inline).collect();
        if sources.is_empty() {
            return copied;
        }
        for source in &sources {
            copied.add_keys(&source.text);
        }
        for source in sources.iter().filter(|source| !source.is_lost) {
            for found in copied.found_in(&source.text) {
                *copied.counts.entry(found.key).or_default() += 1;
            }
        }
        copied.core = core_extensions(tree);
        copied
    }

    /// Adds the copied sources that `text` joins, with a count of none: its groups that stand in no other one.
    fn add_keys(&mut self, text: &str) {
        let solid = solid_counts(text);
        let mut last = text.len();
        for group in groups(text).into_iter().rev() {
            if group.end <= last
                && let Some(key) = text.get(group.start..group.end)
            {
                last = group.start;
                self.sizes.insert(size_of(&solid, &group));
                self.counts.entry(plain(key).into_owned()).or_default();
            }
        }
    }

    /// The groups of `source` that a copied source holds too.
    fn found_in(&self, source: &str) -> Vec<Found> {
        let solid = solid_counts(source);
        let sized = groups(source)
            .into_iter()
            .filter(|group| self.sizes.contains(&size_of(&solid, group)));
        let known = sized.filter_map(|Group { start, open, end }| {
            let key = plain(source.get(start..end)?);
            self.counts.contains_key(key.as_ref()).then(|| Found {
                key: key.into_owned(),
                start,
                open,
                end,
            })
        });
        known.collect()
    }

    /// Whether the reported source `text` can stand in the written source with `groups`: that holds a group of it more
    /// often than the other copied sources give it.
    pub(super) fn can_stand(&self, text: &str, groups: &HashMap<String, usize>) -> bool {
        let found = self.found_in(text);
        found.is_empty()
            || found.iter().any(|Found { key, .. }| {
                let count = |counts: &HashMap<String, usize>| counts.get(key).copied();
                count(groups) > count(&self.counts)
            })
    }

    /// How often `source` holds each group that a copied source holds too.
    pub(super) fn groups_of(&self, source: &str) -> HashMap<String, usize> {
        let mut groups: HashMap<_, _> = self.counts.keys().map(|key| (key.clone(), 0)).collect();
        for found in self.found_in(source) {
            *groups.entry(found.key).or_default() += 1;
        }
        groups
    }

    /// Marks the constructs of `source` that stand in a copied source, and gives where those stand. Where `source` holds a
    /// group more often than the tree gives it, a text can have given one, and none of them counts.
    pub(super) fn mark(&self, constructs: &mut [Construct], source: &str) -> Vec<Range> {
        if self.counts.is_empty() {
            return Vec::new();
        }
        let mut order: Vec<(Range, usize)> = (constructs.iter().enumerate())
            .filter_map(|(at, construct)| Some((construct.range?, at)))
            .collect();
        order.sort_unstable();
        let mut by_key: HashMap<String, Vec<(Found, u64)>> = HashMap::new();
        for found in self.found_in(source) {
            let content = inside(&order, found.open, found.end)
                .filter_map(|at| constructs.get(at))
                .fold(0, |sum: u64, construct| {
                    sum.wrapping_add(hash_of(&construct.key))
                });
            // A group in a code span or a comment reads as nothing.
            if content != 0 || inside(&order, found.start, found.end).next().is_some() {
                by_key
                    .entry(found.key.clone())
                    .or_default()
                    .push((found, content));
            }
        }
        let mut standing = Vec::new();
        for (key, found) in by_key {
            let name = key.strip_prefix(':').and_then(|key| key.split('[').next());
            let core = found.first().zip(name).and_then(|((_, content), name)| {
                self.core.get(&(name.to_string(), *content)).copied()
            });
            let given = self.counts.get(&key).copied().unwrap_or_default();
            if found.len() <= given + core.unwrap_or_default() && given > 0 {
                standing.extend(found.into_iter().map(|(found, _)| (found.start, found.end)));
            }
        }
        for &(start, end) in &standing {
            for at in inside(&order, start, end) {
                if let Some(construct) = constructs.get_mut(at) {
                    construct.origin = Origin::Copied;
                }
            }
        }
        joined(standing)
    }
}

fn size_of(solid: &[usize], group: &Group) -> usize {
    let count = |at: usize| solid.get(at).copied().unwrap_or_default();
    count(group.end) - count(group.start)
}

/// The constructs of `order` that stand between `from` and `to`.
fn inside(order: &[(Range, usize)], from: usize, to: usize) -> impl Iterator<Item = usize> + '_ {
    let first = order.partition_point(|((start, _), _)| *start < from);
    let rest = order.get(first..).unwrap_or_default().iter();
    rest.take_while(move |((start, _), _)| *start < to)
        .filter(move |((_, end), _)| *end <= to)
        .map(|(_, at)| *at)
}

/// How often `tree` holds each core extension, by its name and the sum of what it holds.
fn core_extensions(tree: &Constructs) -> HashMap<(String, u64), usize> {
    let mut contents = vec![0_u64; tree.core.len()];
    for construct in &tree.found {
        let mut next = construct.core;
        while let Some(at) = next
            && let Some(content) = contents.get_mut(at)
        {
            *content = content.wrapping_add(hash_of(&construct.key));
            next = tree.core.get(at).and_then(|core| core.above);
        }
    }
    let mut counts = HashMap::new();
    for (core, content) in tree.core.iter().zip(contents) {
        *counts.entry((core.name.clone(), content)).or_default() += 1;
    }
    counts
}

/// `ranges` in order, without those that stand in another one.
fn joined(mut ranges: Vec<Range>) -> Vec<Range> {
    ranges.sort_unstable();
    ranges.dedup_by(|next, range| {
        let is_inside = next.0 < range.1;
        if is_inside {
            range.1 = range.1.max(next.1);
        }
        is_inside
    });
    ranges
}

/// Whether one of `ranges`, which are in order, holds `at`.
pub(super) fn holds(ranges: &[Range], at: usize) -> bool {
    let behind = ranges.partition_point(|(_, end)| *end <= at);
    ranges.get(behind).is_some_and(|(start, _)| *start <= at)
}
