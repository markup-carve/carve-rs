//! The sources of inline extensions and citations, which the writer copies. Where they stand in the written source, no
//! backslash goes into them: it would change what the tree holds.

use super::{Construct, Constructs, Origin, Range, ty};
use crate::view::V;
use crate::write::node::s;
use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

/// What the place of an extension is counted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Measure {
    /// The letters of the source in front of it.
    InFront,
    /// Those from its start on.
    Behind,
    /// The letters that the nodes show up to its end.
    Shown,
}

impl Measure {
    const ALL: [Self; 3] = [Self::Behind, Self::InFront, Self::Shown];

    /// The measures to try for a source with `written` letters whose parse holds `read` ones. Where the parse drops some,
    /// as the number of a list, only the places on one side of them are the same.
    fn all_for(written: usize, read: usize) -> &'static [Self] {
        if written == read {
            &[Self::InFront]
        } else {
            &Self::ALL
        }
    }
}

type Places = HashSet<(Measure, usize)>;

/// Where an extension stands: the letters of the source in front of it and from its start on, and the shown ones up to
/// its end.
#[derive(Debug, Clone, Copy)]
struct Position {
    in_front: usize,
    behind: usize,
    shown: usize,
}

impl Position {
    fn at(self, measure: Measure) -> (Measure, usize) {
        let count = match measure {
            Measure::InFront => self.in_front,
            Measure::Behind => self.behind,
            Measure::Shown => self.shown,
        };
        (measure, count)
    }

    fn places(self) -> [(Measure, usize); 3] {
        Measure::ALL.map(|measure| self.at(measure))
    }
}

/// A source that the writer copies. Those of inline neighbors are one.
#[derive(Debug, Clone)]
pub(super) struct CopiedSource {
    pub(super) text: String,
    pub(super) is_inline: bool,
    /// Whether the write reports its node, whose fallback mostly stands there then.
    pub(super) is_lost: bool,
    /// How many letters of the tree stand up to its end.
    pub(super) end: usize,
    /// How many letters of the source stand in front of it.
    pub(super) place: usize,
}

/// An inline extension that is written from its children.
#[derive(Debug)]
pub(super) struct Core {
    name: String,
    /// The index of the next one above it.
    pub(super) above: Option<usize>,
    /// Where it starts in the source.
    start: Option<usize>,
    /// How many letters of the source stand in front of it, those that a text spells markup with too.
    place: usize,
    /// Its letters among those of the tree.
    pub(super) letters: std::ops::Range<usize>,
}

impl Core {
    /// `node` if it is one. `count` letters of the tree and `place` letters of the source stand in front of it.
    pub(super) fn of(
        node: V<'_>,
        above: Option<usize>,
        count: usize,
        place: usize,
    ) -> Option<Self> {
        let is_core = ty(node) == "inline_extension" && node.get("source").is_none();
        let name = s(node, "name").filter(|_| is_core)?;
        Some(Self {
            name: name.to_string(),
            above,
            start: node.offsets().map(|(start, _)| start),
            place,
            letters: count..count,
        })
    }

    /// Where it stands among the `written` letters of the source.
    fn position(&self, written: usize) -> Position {
        Position {
            in_front: self.place,
            behind: written.saturating_sub(self.place),
            shown: self.letters.end,
        }
    }
}

/// A bracket group of a source, with the `:name` in front of it.
struct Group {
    start: usize,
    end: usize,
}

/// The bracket groups of `source`, in the order of their closers. An escaped bracket opens none in another one. One
/// outside of them can be that of a citation with a backslash in front.
fn groups(source: &str) -> Vec<Group> {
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
    /// The places of each source that is one group, in each measure.
    places: HashMap<String, Places>,
    /// Those of each core extension, by its name and what it holds.
    core: HashMap<(String, u64), Places>,
    /// How many letters the source holds for the tree.
    written: usize,
    /// How many core extensions the tree has.
    own_core_count: usize,
    /// How many extensions the core ones and the copied sources give at least.
    core_count: usize,
}

/// A group of a source that has the spelling of a copied one.
struct Found {
    key: String,
    start: usize,
    end: usize,
}

impl Copied {
    /// `sources`, which the writer copies for the tree with the constructs `tree`.
    pub(super) fn of(sources: &[CopiedSource], tree: &Constructs) -> Self {
        let mut copied = Self {
            written: tree.written,
            own_core_count: tree.core.len(),
            ..Self::default()
        };
        for (core, content) in tree.core.iter().zip(core_contents(tree)) {
            let key = (core.name.clone(), content);
            let places = copied.core.entry(key).or_default();
            places.extend(core.position(tree.written).places());
        }
        let sources: Vec<_> = sources.iter().filter(|source| source.is_inline).collect();
        let standing = sources.iter().filter(|source| !source.is_lost);
        let extensions = standing.filter(|source| source.text.starts_with(':'));
        copied.core_count = tree.core.len() + extensions.count();
        if sources.is_empty() {
            return copied;
        }
        for source in &sources {
            copied.add_keys(&source.text);
        }
        for source in sources.iter().filter(|source| !source.is_lost) {
            for found in copied.found_in(&source.text) {
                if (found.start, found.end) == (0, source.text.len()) {
                    let places = copied.places.entry(found.key.clone()).or_default();
                    let position = Position {
                        in_front: source.place,
                        behind: tree.written.saturating_sub(source.place),
                        shown: source.end,
                    };
                    places.extend(position.places());
                }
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

    /// Marks the constructs of `source` that stand in a copied source, and gives where those stand. Where `source` holds a
    /// group more often than the tree gives it, a text can have given one, and only those at their places count. So do
    /// the core extensions there.
    pub(super) fn mark(&self, read: &mut Constructs, source: &str) -> Vec<Range> {
        let has_other_cores = !self.core.is_empty() && read.core.len() > self.core_count;
        if self.counts.is_empty() && !has_other_cores {
            return Vec::new();
        }
        let mut order: Vec<(Range, usize)> = (read.found.iter().enumerate())
            .filter_map(|(at, construct)| Some((construct.range?, at)))
            .collect();
        order.sort_unstable();
        let mut by_key: HashMap<String, Vec<Range>> = HashMap::new();
        let mut idle: HashMap<String, usize> = HashMap::new();
        for Found { key, start, end } in self.found_in(source) {
            // A group in a code span or a comment reads as nothing.
            if inside(&order, start, end).next().is_some() {
                by_key.entry(key).or_default().push((start, end));
            } else {
                *idle.entry(key).or_default() += 1;
            }
        }
        // A label that what stands behind it takes reads as nothing too, and the text that spells it is no copy.
        by_key.retain(|key, _| !is_label(key) || !idle.contains_key(key));
        let mut standing = self.standing(by_key, read);
        if has_other_cores {
            standing.extend(self.cores_at_places(read));
        }
        let standing = joined(standing);
        for &(start, end) in &standing {
            for at in inside(&order, start, end) {
                if let Some(construct) = read.found.get_mut(at) {
                    construct.origin = Origin::Copied;
                }
            }
        }
        standing
    }

    /// The core extensions of `read` that stand at the places of the same ones of the tree.
    fn cores_at_places(&self, read: &Constructs) -> Vec<Range> {
        let cores: Vec<_> = read.core.iter().zip(core_contents(read)).collect();
        let held_by = |measure: &Measure| -> HashSet<usize> {
            let held = cores.iter().filter(|(core, content)| {
                let places = self.core.get(&(core.name.clone(), *content));
                let at = core.position(read.written).at(*measure);
                places.is_some_and(|places| places.contains(&at))
            });
            held.filter_map(|(core, _)| core.start).collect()
        };
        let measures = Measure::all_for(self.written, read.written);
        let mut held = HashSet::new();
        for measure in measures {
            held = held_by(measure);
            if held.len() == self.own_core_count {
                break;
            }
        }
        // A text can give one its attributes.
        let is_bare = |c: &&Construct| c.ty == "inline_extension" && c.attributes.is_empty();
        let ranges = read.found.iter().filter(is_bare).filter_map(|c| c.range);
        ranges.filter(|(start, _)| held.contains(start)).collect()
    }

    /// Those of the groups `by_key` of the source `read` that a copied source gave.
    fn standing(&self, by_key: HashMap<String, Vec<Range>>, read: &Constructs) -> Vec<Range> {
        let cores = OnceCell::new();
        let mut standing = Vec::new();
        for (key, found) in by_key {
            let given = self.counts.get(&key).copied().unwrap_or_default();
            if found.len() <= given {
                standing.extend(found);
            } else if given > 0 {
                let cores = cores.get_or_init(|| ReadCores::of(read));
                standing.extend(self.copies_among(&key, found, given, cores));
            }
        }
        standing
    }

    /// Those of the groups `found` with the text `key` that are copies, of which the tree has `given`. A core extension
    /// can have the text too.
    fn copies_among(
        &self,
        key: &str,
        found: Vec<Range>,
        given: usize,
        cores: &ReadCores,
    ) -> Vec<Range> {
        let first = found.first().and_then(|(start, _)| cores.found.get(start));
        let core = first.zip(name_of(key));
        let core =
            core.and_then(|((_, content), name)| self.core.get(&(name.to_string(), *content)));
        let core = core.into_iter().flatten().copied();
        let core: Vec<_> = core.collect();
        let copies = self.places.get(key).into_iter().flatten();
        let places: Places = copies.chain(&core).copied().collect();
        for measure in Measure::all_for(self.written, cores.written) {
            let core_count = core.iter().filter(|(of, _)| of == measure).count();
            if found.len() <= given + core_count {
                return found;
            }
            let is_at_place = |(start, _): &&Range| {
                let core = cores.found.get(start);
                core.is_some_and(|(position, _)| places.contains(&position.at(*measure)))
            };
            let at_places: Vec<_> = found.iter().filter(is_at_place).copied().collect();
            if at_places.len() == given + core_count {
                return at_places;
            }
        }
        Vec::new()
    }
}

/// Whether the group `key` reads as something only where a definition has its label.
fn is_label(key: &str) -> bool {
    let label = key.strip_prefix('[').and_then(|key| key.strip_suffix(']'));
    label.is_some_and(|label| !label.contains(|c: char| c.is_ascii_punctuation()))
}

/// The name of the extension that the group `key` spells.
fn name_of(key: &str) -> Option<&str> {
    key.strip_prefix(':')?.split('[').next()
}

/// The place of each core extension of a source and what it holds, by where it starts.
struct ReadCores {
    found: HashMap<usize, (Position, u64)>,
    /// How many letters the source holds for its nodes.
    written: usize,
}

impl ReadCores {
    fn of(read: &Constructs) -> Self {
        let cores = read.core.iter().zip(core_contents(read));
        let cores = cores.filter_map(|(core, content)| {
            Some((core.start?, (core.position(read.written), content)))
        });
        Self {
            found: cores.collect(),
            written: read.written,
        }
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

/// A hash of what each core extension of `tree` holds: its constructs and its letters.
fn core_contents(tree: &Constructs) -> Vec<u64> {
    let mut contents = vec![0_u64; tree.core.len()];
    for construct in &tree.found {
        if let Some(sum) = construct.core.and_then(|at| contents.get_mut(at)) {
            *sum = sum.wrapping_add(hash_of(&construct.key));
        }
    }
    // Each one stands behind the one above it.
    for (at, core) in tree.core.iter().enumerate().rev() {
        let content = contents.get(at).copied().unwrap_or_default();
        if let Some(sum) = core.above.and_then(|above| contents.get_mut(above)) {
            *sum = sum.wrapping_add(content);
        }
    }
    let letters = letter_hashes(tree).into_iter();
    let contents = contents.into_iter().zip(letters);
    contents.map(|(sum, letters)| sum ^ letters).collect()
}

/// A hash of the letters of each core extension of `tree`. One pass over all letters gives those of nested ones too.
fn letter_hashes(tree: &Constructs) -> Vec<u64> {
    const BASE: u64 = 0x9e37_79b9_7f4a_7c15;
    if tree.core.is_empty() {
        return Vec::new();
    }
    let (mut hash, mut power) = (0_u64, 1_u64);
    let mut hashes = vec![(hash, power)];
    hashes.extend(tree.order.letters().iter().map(|letter| {
        hash = hash.wrapping_mul(BASE).wrapping_add(u64::from(*letter));
        power = power.wrapping_mul(BASE);
        (hash, power)
    }));
    let at = |count: usize| hashes.get(count).copied().unwrap_or_default();
    let cores = tree.core.iter().map(|core| {
        let count = core.letters.end.saturating_sub(core.letters.start);
        let before = at(core.letters.start).0.wrapping_mul(at(count).1);
        at(core.letters.end).0.wrapping_sub(before)
    });
    cores.collect()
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
