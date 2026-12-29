//! The sources of inline extensions and citations, which the writer copies, and the core extensions and comments that it
//! writes. Where they stand in the written source, no backslash goes into them: it would change what the tree holds.

use super::order::SharedLetters;
use super::{Construct, Constructs, Origin, Part, Range, s, ty, verbatim_key};
use crate::ast::NodeKind;
use crate::view::V;
use crate::write::grammar::delimiter;
use crate::write::written_letters::is_kept;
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

/// A core extension, a comment or a mark such as strong of the tree.
#[derive(Debug)]
pub(super) struct Standing {
    /// What the construct at its place in the source is.
    kind: String,
    /// How many written letters stand in front of it.
    place: usize,
}

impl Standing {
    /// `node` if it is one, behind `place` written letters.
    pub(super) fn of(node: V<'_>, place: usize) -> Option<Self> {
        let kind = match ty(node) {
            COMMENT => COMMENT.to_string(),
            "inline_extension" if node.get("source").is_none() => extension_kind(s(node, "name")?),
            mark if is_mark(mark) => mark.to_string(),
            _ => return None,
        };
        Some(Self { kind, place })
    }
}

fn is_mark(ty: &str) -> bool {
    delimiter(NodeKind::from_name(ty)).is_some()
}

fn extension_kind(name: &str) -> String {
    verbatim_key("inline_extension", &name.to_lowercase())
}

/// The kind that a [`Standing`] node at the place of `construct` has.
fn kind_of(construct: &Construct) -> Option<&str> {
    match construct.part {
        Part::Comment => Some(COMMENT),
        Part::Node if construct.ty == "inline_extension" || is_mark(&construct.ty) => {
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
struct Group {
    start: usize,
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

/// What the tree copies, and what else of it can have the same spelling.
#[derive(Debug, Default)]
pub(super) struct Copied {
    /// How often the copied sources hold each group.
    counts: HashMap<String, usize>,
    sizes: HashSet<usize>,
    /// The places of each group in the written letters.
    places: HashMap<String, Vec<usize>>,
    /// Those of the standing nodes, by their kind.
    standing: HashMap<String, Vec<usize>>,
    written: Vec<char>,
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
        for Standing { kind, place } in std::mem::take(&mut tree.standing) {
            copied.standing.entry(kind).or_default().push(place);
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

    /// The kinds of standing nodes of which `read` holds a construct more often than it is `wanted`.
    fn surplus_kinds<'c>(
        &self,
        read: &'c [Construct],
        wanted: &HashMap<String, usize>,
    ) -> HashSet<&'c str> {
        let is_known = |kind: &&str| *kind == COMMENT || self.standing.contains_key(*kind);
        let mut counts: HashMap<&str, (usize, &str)> = HashMap::new();
        for construct in read {
            if let Some(kind) = kind_of(construct).filter(is_known) {
                counts.entry(&construct.key).or_insert((0, kind)).0 += 1;
            }
        }
        let surplus = counts.into_iter().filter(|(key, (count, _))| {
            let wanted = wanted.get(*key).copied().unwrap_or_default();
            *count > wanted
        });
        surplus.map(|(_, (_, kind))| kind).collect()
    }

    /// Marks the nodes of `read` that stand for one of the tree. A text in such a node can still spell something.
    fn mark_nodes(
        &self,
        read: &mut [Construct],
        wanted: &HashMap<String, usize>,
        places: &SourcePlaces<'_>,
    ) {
        let surplus = self.surplus_kinds(read, wanted).into_iter();
        let held: HashMap<String, HashSet<Shared>> = surplus
            .map(|kind| (kind.to_string(), places.of(self.standing.get(kind))))
            .collect();
        if held.is_empty() {
            return;
        }
        // A text can give one its attributes.
        let bare = read
            .iter_mut()
            .filter(|c| c.own_range && c.attributes.is_empty());
        for construct in bare {
            let place = construct.range.map(|(start, _)| start);
            if let Some(held) = kind_of(construct).and_then(|kind| held.get(kind))
                && let Some(place) = place.map(|start| places.at(start))
                // The tree has no letters for a comment that the writer adds, as to an empty body.
                && (held.contains(&place) || (construct.part == Part::Comment && !place.1))
            {
                construct.origin = Origin::Tree;
            }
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
                let held = places.of(self.places.get(&key));
                let found = found.into_iter();
                copies.extend(found.filter(|(start, _)| held.contains(&places.at(*start))));
            }
        }
        copies
    }
}

/// Finds the places of the tree in one source.
struct SourcePlaces<'c> {
    copied: &'c Copied,
    source: &'c str,
    letters: OnceCell<SourceLetters>,
}

impl SourcePlaces<'_> {
    fn letters(&self) -> &SourceLetters {
        self.letters.get_or_init(|| SourceLetters::of(self.source))
    }

    fn shared(&self) -> &SharedLetters {
        self.copied.shared.get_or_init(|| {
            let source: Vec<char> = self.source.chars().filter(|c| is_kept(*c)).collect();
            SharedLetters::of(&self.copied.written, &source)
        })
    }

    /// The shared places of `places` in the written letters.
    fn of(&self, places: Option<&Vec<usize>>) -> HashSet<Shared> {
        let places = places.into_iter().flatten();
        places.map(|at| self.shared().left_place(*at)).collect()
    }

    /// The shared place of the byte `at` of the source.
    fn at(&self, at: usize) -> Shared {
        self.shared().right_place(self.letters().count_before(at))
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
