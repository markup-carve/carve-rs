//! The sources of inline extensions and citations, which the writer copies, and the core extensions and comments that it
//! writes. Where they stand in the written source, no backslash goes into them: it would change what the tree holds.

use super::order::SharedLetters;
use super::{Construct, Constructs, Origin, Part, Range};
use crate::ast::NodeKind;
use crate::write::inline::is_inline_node;
use crate::write::written_letters::{Written, WrittenPlace, is_kept, is_sign};
use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

/// A source that the writer copies. Those of inline neighbors are one.
#[derive(Debug, Clone)]
pub(super) struct CopiedSource {
    pub(super) text: String,
    pub(super) is_inline: bool,
    /// Whether the write reports its node, whose fallback mostly stands there then.
    pub(super) is_lost: bool,
    /// How many letters of the tree stand up to its end.
    pub(super) end: usize,
    /// How many written letters stand in front of it.
    pub(super) place: usize,
}

/// The kind of all comments: the writer can change the value of one.
const COMMENT: &str = "comment";

/// What the construct of an inline node of the tree is at its place in the source. A text that spells the same can stand
/// elsewhere.
fn kind_of(construct: &Construct) -> Option<&str> {
    match construct.part {
        Part::Comment => Some(COMMENT),
        Part::Node | Part::Code if is_inline_node(NodeKind::from_name(&construct.ty)) => {
            Some(&construct.key)
        }
        _ => None,
    }
}

/// A place in the letters that the tree and the source share: how many stand in front of it, and whether one is there.
type Shared = (usize, bool);

/// Where each letter of a source stands.
struct SourceLetters(Vec<usize>);

impl SourceLetters {
    fn of(source: &str) -> Self {
        let places = source.char_indices().filter(|(_, c)| is_kept(*c));
        Self(places.map(|(at, _)| at).collect())
    }

    fn count_before(&self, at: usize) -> usize {
        self.0.partition_point(|place| *place < at)
    }
}

/// A bracket group of a source, with the `:name` in front of it.
pub(super) struct Group {
    pub(super) start: usize,
    pub(super) end: usize,
}

/// The bracket groups of `source`, in the order of their closers. An escaped bracket opens none in another one. One
/// outside of them can be that of a citation with a backslash in front.
pub(super) fn groups(source: &str) -> Vec<Group> {
    let bytes = source.as_bytes();
    let mut open = Vec::new();
    let mut groups = Vec::new();
    let mut is_escaped = false;
    let mut last_escaped = None;
    for (at, byte) in bytes.iter().enumerate() {
        match byte {
            b'[' if is_escaped && open.is_empty() => last_escaped = at.checked_sub(1),
            _ if is_escaped => {}
            b'[' => open.push(at),
            b']' => {
                let start = open.pop().map(|open| name_start(bytes, open));
                let start = start.or_else(|| last_escaped.take());
                groups.extend(start.map(|start| Group { start, end: at + 1 }));
            }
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

/// What the tree copies, and what else of it can have the same spelling.
#[derive(Debug, Default)]
pub(super) struct Copied {
    /// How often the copied sources hold each group.
    counts: HashMap<String, usize>,
    sizes: HashSet<usize>,
    /// The places of each group in the written letters.
    places: HashMap<String, Vec<usize>>,
    /// Those of the inline nodes that the source holds as themselves, with their kinds.
    nodes: Vec<(String, WrittenPlace)>,
    written: Written,
    /// The written letters beside those of the source. A backslash is no letter, so they are the same in each round.
    shared: OnceCell<SharedLetters>,
}

/// A group of a source that has the spelling of a copied one.
struct Found {
    key: String,
    start: usize,
    end: usize,
}

impl Copied {
    /// `sources`, which the writer copies for the tree with the constructs `tree`.
    pub(super) fn of(sources: &[CopiedSource], tree: &mut Constructs) -> Self {
        let mut copied = Self {
            written: std::mem::take(&mut tree.written),
            ..Self::default()
        };
        for construct in &tree.found {
            if let Some(kind) = kind_of(construct)
                && !tree.unmarked.contains(&construct.place)
                && let Some(place) = copied.written.places.get(construct.place)
            {
                copied.nodes.push((kind.to_string(), place.clone()));
            }
        }
        let sources: Vec<_> = sources.iter().filter(|source| source.is_inline).collect();
        for source in &sources {
            copied.add_keys(&source.text);
        }
        for source in sources.iter().filter(|source| !source.is_lost) {
            let letters = SourceLetters::of(&source.text);
            for found in copied.found_in(&source.text) {
                let place = source.place + letters.count_before(found.start);
                let places = copied.places.entry(found.key.clone()).or_default();
                places.push(place);
                *copied.counts.entry(found.key).or_default() += 1;
            }
        }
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
        let known = sized.filter_map(|Group { start, end }| {
            let key = plain(source.get(start..end)?);
            self.counts.contains_key(key.as_ref()).then(|| Found {
                key: key.into_owned(),
                start,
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

    /// Marks the constructs of `source` that stand in a copied source or for a node of the tree, and gives where the copied
    /// sources stand. Where `source` holds a group or a kind more often than the tree gives it, a text can have given one, and only
    /// those at their places count. The tree holds each construct `wanted` times.
    pub(super) fn mark(
        &self,
        read: &mut [Construct],
        source: &str,
        wanted: &HashMap<String, usize>,
    ) -> Vec<Range> {
        let places = SourcePlaces {
            copied: self,
            source,
            letters: OnceCell::new(),
            signs: OnceCell::new(),
        };
        self.mark_nodes(read, wanted, &places);
        if self.counts.is_empty() {
            return Vec::new();
        }
        let mut order: Vec<(Range, usize)> = (read.iter().enumerate())
            .filter_map(|(at, construct)| Some((construct.range?, at)))
            .collect();
        order.sort_unstable();
        let mut by_key: HashMap<String, Vec<Range>> = HashMap::new();
        for Found { key, start, end } in self.found_in(source) {
            // A group in a code span or a comment reads as nothing.
            if inside(&order, start, end).next().is_some() {
                by_key.entry(key).or_default().push((start, end));
            }
        }
        let standing = joined(self.copies(by_key, &places));
        for &(start, end) in &standing {
            for at in inside(&order, start, end) {
                if let Some(construct) = read.get_mut(at) {
                    construct.origin = Origin::Tree;
                }
            }
        }
        standing
    }

    /// The kinds of the nodes of `read` with a construct that it holds more often than it is `wanted`.
    fn surplus_kinds(read: &[Construct], wanted: &HashMap<String, usize>) -> HashSet<String> {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for construct in read {
            *counts.entry(&construct.key).or_default() += 1;
        }
        let is_surplus = |c: &Construct| {
            counts.get(c.key.as_str()) > Some(&wanted.get(&c.key).copied().unwrap_or_default())
        };
        let nodes = read.chunk_by(|one, next| one.place == next.place);
        let surplus = nodes.filter(|node| node.iter().any(is_surplus));
        let kinds = surplus.flat_map(|node| node.iter().filter_map(kind_of));
        kinds.map(str::to_string).collect()
    }

    /// Marks the nodes of `read` that stand for one of the tree. A text in such a node can still spell something.
    fn mark_nodes(
        &self,
        read: &mut [Construct],
        wanted: &HashMap<String, usize>,
        places: &SourcePlaces<'_>,
    ) {
        let surplus = Self::surplus_kinds(read, wanted);
        if surplus.is_empty() {
            return;
        }
        let mut held: HashMap<(&str, Shared), Vec<Candidate>> = HashMap::new();
        for (kind, place) in self.nodes.iter().filter(|(kind, _)| surplus.contains(kind)) {
            let start = places.of_tree(place.letters.start);
            held.entry((kind, start)).or_default().push(Candidate {
                end: places.of_tree(place.letters.end).0,
                at: place.signs,
            });
        }
        let mut found: HashMap<(&str, Shared), Vec<(usize, Candidate)>> = HashMap::new();
        let mut marked = HashSet::new();
        // A text can give one its attributes.
        let bare = read
            .iter()
            .filter(|c| c.own_range && c.attributes.is_empty());
        for construct in bare {
            let Some(kind) = kind_of(construct).filter(|kind| surplus.contains(*kind)) else {
                continue;
            };
            let Some((start, end)) = construct.range else {
                continue;
            };
            let (at, start) = (start, places.at(start));
            // The tree has no letters for a comment that the writer adds, as to an empty body.
            if kind == COMMENT && !start.1 {
                marked.insert(construct.place);
            } else if held.contains_key(&(kind, start)) {
                let end = places.at(end).0;
                let node = (construct.place, Candidate { end, at });
                found.entry((kind, start)).or_default().push(node);
            }
        }
        for (place, candidates) in found {
            let tree = held.remove(&place).unwrap_or_default();
            marked.extend(places.matched(candidates, tree));
        }
        for construct in read.iter_mut().filter(|c| marked.contains(&c.place)) {
            construct.origin = Origin::Tree;
        }
    }

    /// Those of the groups `by_key` that a copied source gave.
    fn copies(&self, by_key: HashMap<String, Vec<Range>>, places: &SourcePlaces<'_>) -> Vec<Range> {
        let mut copies = Vec::new();
        for (key, found) in by_key {
            let given = self.counts.get(&key).copied().unwrap_or_default();
            if found.len() <= given {
                copies.extend(found);
            } else if given > 0 {
                let held = self.places.get(&key).into_iter().flatten();
                let held: HashSet<Shared> = held.map(|at| places.of_tree(*at)).collect();
                let found = found.into_iter();
                copies.extend(found.filter(|(start, _)| held.contains(&places.at(*start))));
            }
        }
        copies
    }
}

/// A node that starts at the same shared letters as others of its kind.
struct Candidate {
    /// How many shared letters stand up to its end.
    end: usize,
    /// What tells it from one with the same letters: for a node of the source where it starts, and for one of the tree how
    /// many signs stand in front of it.
    at: usize,
}

/// The nodes that start and end at the same shared letters.
#[derive(Default)]
struct Twins {
    /// Those of the source, with their starts.
    found: Vec<(usize, usize)>,
    /// How many signs stand in front of each one of the tree.
    signs: Vec<usize>,
}

/// Finds the places of the tree in one source.
struct SourcePlaces<'c> {
    copied: &'c Copied,
    source: &'c str,
    letters: OnceCell<SourceLetters>,
    signs: OnceCell<Vec<(usize, usize)>>,
}

impl SourcePlaces<'_> {
    fn letters(&self) -> &SourceLetters {
        self.letters.get_or_init(|| SourceLetters::of(self.source))
    }

    fn shared(&self) -> &SharedLetters {
        self.copied.shared.get_or_init(|| {
            let source: Vec<char> = self.source.chars().filter(|c| is_kept(*c)).collect();
            SharedLetters::of(&self.copied.written.letters, &source)
        })
    }

    /// The shared place of `at` in the written letters.
    fn of_tree(&self, at: usize) -> Shared {
        self.shared().left_place(at)
    }

    /// The shared place of the byte `at` of the source.
    fn at(&self, at: usize) -> Shared {
        self.shared().right_place(self.letters().count_before(at))
    }

    /// Where each sign of the source stands, and how many signs of the tree are in front of it. The source holds those of the
    /// tree and the marks of its nodes, so between two shared letters each sign is the next equal one.
    fn signs(&self) -> Vec<(usize, usize)> {
        let written = &self.copied.written.signs;
        let gap_of = |(letters, _): &(usize, char)| self.of_tree(*letters).0;
        let (mut letters, mut next) = (0, 0);
        let mut signs = Vec::new();
        for (at, c) in self.source.char_indices() {
            if is_kept(c) {
                letters += 1;
            } else if is_sign(c) {
                let gap = self.shared().right_place(letters).0;
                let rest = written.get(next..).unwrap_or_default().iter();
                next += rest.take_while(|sign| gap_of(sign) < gap).count();
                signs.push((at, next));
                let sign = written.get(next);
                next += usize::from(sign.is_some_and(|sign| sign.1 == c && gap_of(sign) == gap));
            }
        }
        signs
    }

    /// How many signs of the tree stand in front of the byte `at` of the source.
    fn signs_before(&self, at: usize) -> usize {
        let signs = self.signs.get_or_init(|| self.signs());
        let place = signs.partition_point(|(place, _)| *place < at);
        let next = signs.get(place).map(|(_, count)| *count);
        next.unwrap_or(self.copied.written.signs.len())
    }

    /// The nodes `found` in the source at one place that stand for those of the `tree` there: as many as these, first the
    /// ones with an equal end. Both are in document order.
    fn matched(&self, found: Vec<(usize, Candidate)>, tree: Vec<Candidate>) -> Vec<usize> {
        if found.len() <= tree.len() {
            return found.into_iter().map(|(node, _)| node).collect();
        }
        let mut left = tree.len();
        let mut by_end: HashMap<usize, Twins> = HashMap::new();
        for one in tree {
            by_end.entry(one.end).or_default().signs.push(one.at);
        }
        let mut nodes = Vec::new();
        let mut others = Vec::new();
        for (node, one) in found {
            match by_end.get_mut(&one.end) {
                Some(twins) => twins.found.push((node, one.at)),
                None => others.push(node),
            }
        }
        for twins in by_end.into_values() {
            let (own, other) = self.by_signs(twins);
            left -= own.len();
            nodes.extend(own);
            others.extend(other);
        }
        others.sort_unstable();
        nodes.extend(others.into_iter().take(left));
        nodes
    }

    /// Splits the nodes found in the source into those that stand for one of the tree and the others.
    fn by_signs(&self, Twins { found, signs }: Twins) -> (Vec<usize>, Vec<usize>) {
        let (mut own, mut others) = (Vec::new(), Vec::new());
        let mut signs = signs.into_iter().peekable();
        let mut left = found.len();
        for (node, start) in found {
            let is_needed = left <= signs.len();
            let before = self.signs_before(start);
            let own_signs = signs.next_if(|signs| is_needed || *signs <= before);
            let nodes = if own_signs.is_some() {
                &mut own
            } else {
                &mut others
            };
            nodes.push(node);
            left -= 1;
        }
        (own, others)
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
