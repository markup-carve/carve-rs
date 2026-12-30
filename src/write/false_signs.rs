//! C2-W-117: a text that reads back as a sign of smart punctuation beside another loss. The comparison of a group stops at
//! that loss, so it does not name the text. The characters of the tree and of its source are aligned instead (carve-js
//! `write-moved-text.ts` and `write-own-escapes.ts`). This reads the finished write, as other steps choose their source by
//! its reports.

use super::align_runs::align_runs;
use super::hidden_losses::is_written_slot;
use super::host_claims::for_each_value;
use super::live_text::Losses;
use super::located::{in_document_order, loss_entry};
use super::node::{children, for_each_slot, id, kind, places, s, span, text};
use super::pair_blocks::{Pair, pair_blocks, pair_unique};
use super::read_back::{ReadBack, parse};
use super::smart::source;
use super::stray_code::Written;
use crate::api::{ByteRange, Entry};
use crate::ast::NodeKind;
use crate::hash::{AddrHasher, AddrSet};
use crate::view::{Arr, V};
use std::collections::HashMap;
use std::hash::Hasher;
use std::ops::Range;

/// Characters of a run compared at most.
const MAX_LENGTH: usize = 200_000;

/// Stands in front of the value of a comment, so that an empty comment has a character too.
const COMMENT_START: i32 = -1;
/// The marks around the content of a wrapper that is not lost, so that no character aligns across its edge.
const WRAPPER_START: i32 = -2;
const WRAPPER_END: i32 = -3;
/// Stands for the value of a verbatim block, which gives no text.
const VERBATIM: i32 = -4;
const LINE_FEED: i32 = 10;

/// `written`, a write of `doc`, with a report for each text that has a character in a sign of its source. The report of a
/// node around the text stands for that of the text (C2-W-124).
pub(crate) fn with_false_signs(
    doc: V<'_>,
    (output, mut entries): Written,
    read_back: &ReadBack<'_>,
) -> Written {
    let is_unread =
        |entry: &Entry| entry.code == "writer-refused" || entry.path.as_deref() == Some("");
    if entries.is_empty() || entries.iter().any(is_unread) {
        return (output, entries);
    }
    let losses = Losses::of(doc, &entries);
    // A parse that another step made costs nothing, so the count that saves one is left out.
    let is_read = read_back.holds(&output);
    if !is_read && !may_hold_false_sign(doc, &output, &losses) {
        return (output, entries);
    }
    let shared = read_back.of(&output);
    let shared = shared.map(|read| texts_in_signs(doc, read, &losses));
    let found = shared.unwrap_or_else(|| {
        let arena = crate::Arena::for_input(&output);
        let read = parse(&output, &arena);
        read.map_or_else(Vec::new, |read| texts_in_signs(doc, read, &losses))
    });
    if found.is_empty() {
        return (output, entries);
    }
    let wanted: AddrSet<usize> = found.iter().map(|node| id(*node)).collect();
    let places = places(doc, &wanted);
    entries.extend(found.into_iter().filter_map(|node| {
        let (path, _) = places.get(&id(node))?;
        let range = span(node).map(|(start_offset, end_offset)| ByteRange {
            start_offset,
            end_offset,
        });
        Some(loss_entry(
            "field-unspellable",
            "Carve source cannot spell field value of a text node here".into(),
            format!("{path}/value"),
            range,
        ))
    }));
    (output, in_document_order(doc, entries))
}

/// Whether `output` holds a sign more often than the signs and the verbatim values of `doc` that were written. Only then
/// a text can give one, so the others need no parse. A value that is written elsewhere, as a repeated destination is, does
/// not count.
fn may_hold_false_sign(doc: V<'_>, output: &str, losses: &Losses) -> bool {
    let mut signs: HashMap<&str, i64> = HashMap::new();
    for_each_sign(output, &mut |sign| {
        *signs.entry(sign).or_default() += 1;
    });
    if signs.is_empty() {
        return false;
    }
    let mut pending = vec![doc];
    while let Some(node) = pending.pop() {
        if losses.has(node) {
            continue;
        }
        let body = source_body(node);
        let written = body.or_else(|| {
            let field = verbatim_field(node).filter(|field| !losses.has_field(node, field))?;
            s(node, field)
        });
        if let Some(value) = written {
            for_each_sign(value, &mut |sign| {
                if let Some(count) = signs.get_mut(sign) {
                    *count -= 1;
                }
            });
        }
        if body.is_none() {
            for_each_slot(node, false, &mut |slot, path, _| {
                if is_written(node, path, losses) {
                    pending.extend(slot.iter());
                }
            });
        }
    }
    signs.values().any(|count| *count > 0)
}

/// The field of `node` that the source holds as it is, once for each node.
fn verbatim_field(node: V<'_>) -> Option<&'static str> {
    let is_reference = || s(node, "key").is_some();
    match kind(node) {
        NodeKind::Text => None,
        NodeKind::SmartPunctuation => Some("source"),
        NodeKind::Link => (!is_reference()).then_some("href"),
        NodeKind::Image => (!is_reference()).then_some("src"),
        NodeKind::Autolink | NodeKind::LinkReferenceDefinition => Some("href"),
        _ => Some("value"),
    }
}

/// The body of an extension with a source form.
fn source_body(node: V<'_>) -> Option<&str> {
    node.get("source").and_then(|source| s(source, "body"))
}

/// Whether the slot of `node` at `path` has a place in the source.
fn is_written(node: V<'_>, path: &str, losses: &Losses) -> bool {
    let name = path.split('/').next().unwrap_or(path);
    let only = losses.only_slot(node);
    only.is_none_or(|only| only == name)
        && is_written_slot(node, path)
        && !losses.has_field(node, name)
}

/// Calls `found` with each sign of `source`, the longest one at each place. A backslash takes the character behind it.
fn for_each_sign(source: &str, found: &mut dyn FnMut(&'static str)) {
    let bytes = source.as_bytes();
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        at += match byte {
            b'\\' => 2,
            b'!' | b'(' | b'+' | b'-' | b'.' | b'<' | b'=' | b'>' | b'\'' | b'"' => {
                sign_at(bytes.get(at..).unwrap_or_default()).map_or(1, |sign| {
                    found(sign);
                    sign.len()
                })
            }
            _ => 1,
        };
    }
}

/// The longest sign at the start of `bytes`.
fn sign_at(bytes: &[u8]) -> Option<&'static str> {
    let runs = crate::tables::SMART_RUNS.iter();
    let runs = runs.filter_map(|(source, replaced, ..)| replaced.then_some(*source));
    runs.chain(["---", "--", "'", "\""])
        .filter(|sign| bytes.starts_with(sign.as_bytes()))
        .max_by_key(|sign| sign.len())
}

/// The texts of `doc` without a report that have a character in a sign of `read`.
fn texts_in_signs<'t>(doc: V<'t>, read: V<'_>, losses: &Losses) -> Vec<V<'t>> {
    let none = Losses::default();
    let (blocks, read_blocks) = (children(doc), children(read));
    let (outlines, read_outlines) = (outlines(blocks, losses), outlines(read_blocks, &none));
    // Each sign at its own place, so that no text stands in one. This needs no look at the characters.
    if with_signs(&outlines).eq(with_signs(&read_outlines)) {
        return Vec::new();
    }
    let (start, end) = equal_ends(&outlines, &read_outlines);
    let written = Side::of(blocks.slice(start, blocks.len() - end), losses);
    let read = Side::of(read_blocks.slice(start, read_blocks.len() - end), &none);
    let whole = (0..written.prints.len(), 0..read.prints.len());
    let mut found = Vec::new();
    for pair in written.split(&read, &whole, Split::Joined) {
        written.add_found(&read, &pair, &Split::PAST_BOUNDS, &mut found);
    }
    found
}

/// How a range of blocks is split into ranges that stand for each other.
#[derive(Clone, Copy)]
enum Split {
    /// By the characters. A pair with other signs joins the blocks beside it, as a split half can resemble a block.
    Joined,
    /// By the characters alone.
    Codes,
    /// By the letters and digits.
    Letters,
    /// By the place, for blocks with the same letters.
    Place,
}

impl Split {
    /// The splits of a range past the bounds, in order.
    const PAST_BOUNDS: [Self; 3] = [Self::Codes, Self::Letters, Self::Place];
}

/// Whether the runs are within the bounds; if so, each text of `written` in a sign of `read` is added to `found`.
fn add_texts_in_signs<'t>(written: &Run<'t>, read: &Run<'_>, found: &mut Vec<V<'t>>) -> bool {
    if written.is_full || read.is_full {
        return false;
    }
    let Some(targets) = align_runs(&written.codes, &read.codes) else {
        return false;
    };
    for (place, target) in written.places.iter().zip(targets) {
        if let Place::Text(node) = *place
            && let Some(Place::Sign) = target.and_then(|at| read.places.get(at))
            && found.last().is_none_or(|last| id(*last) != id(node))
        {
            found.push(node);
        }
    }
    true
}

/// What a block gives, without its characters.
struct Print {
    codes: u64,
    /// The characters with those that belong to a sign.
    signs: u64,
    /// The letters and digits alone, if there are any: a loss leaves them as they are.
    letters: Option<u64>,
    has_sign: bool,
}

/// The blocks of a tree, which are written with `losses`.
struct Side<'t, 'l> {
    blocks: Option<Arr<'t>>,
    losses: &'l Losses,
    prints: Vec<Print>,
}

impl<'t, 'l> Side<'t, 'l> {
    fn of(blocks: Option<Arr<'t>>, losses: &'l Losses) -> Self {
        let mut run = Run::default();
        let mut pending = Vec::new();
        let prints = blocks.into_iter().flatten().map(|block| {
            run.clear();
            run.fill(Some(block), losses, &mut pending);
            run.print()
        });
        let prints = prints.collect();
        Self {
            blocks,
            losses,
            prints,
        }
    }

    fn keys(&self, at: &Range<usize>, key: impl Fn(&Print) -> Option<u64>) -> Vec<Option<u64>> {
        self.prints(at).iter().map(key).collect()
    }

    /// Adds each text of `pair` in a sign of `read` to `found`. Past the bounds, `pair` is split by the first of `splits`.
    fn add_found(
        &self,
        read: &Side<'_, '_>,
        pair: &Pair,
        splits: &[Split],
        found: &mut Vec<V<'t>>,
    ) {
        let (at, read_at) = pair;
        // Without a sign that the tree does not have there, no text can stand in one.
        if !read.has_sign(read_at) || self.is_same(at, read, read_at) {
            return;
        }
        if add_texts_in_signs(&self.run(at.clone()), &read.run(read_at.clone()), found) {
            return;
        }
        if let Some((split, rest)) = splits.split_first() {
            for part in self.split(read, pair, *split) {
                self.add_found(read, &part, rest, found);
            }
        }
    }

    fn split(&self, read: &Side<'_, '_>, (at, read_at): &Pair, split: Split) -> Vec<Pair> {
        let codes = |print: &Print| Some(print.codes);
        let letters = |print: &Print| print.letters;
        let is_weak = |part: usize, read_part: usize| {
            let (part, read_part) = (at.start + part, read_at.start + read_part);
            !self.is_same(&(part..part + 1), read, &(read_part..read_part + 1))
        };
        let mut pairs = match split {
            Split::Joined => {
                pair_blocks(&self.keys(at, codes), &read.keys(read_at, codes), is_weak)
            }
            Split::Codes => {
                pair_blocks(&self.keys(at, codes), &read.keys(read_at, codes), |_, _| {
                    false
                })
            }
            Split::Letters => pair_unique(&self.keys(at, letters), &read.keys(read_at, letters)),
            Split::Place if at.len() == read_at.len() => {
                let both = self.prints(at).iter().zip(read.prints(read_at)).enumerate();
                let same = both.filter(|(_, (print, read))| print.letters == read.letters);
                same.map(|(part, _)| (part..part + 1, part..part + 1))
                    .collect()
            }
            Split::Place => Vec::new(),
        };
        for (part, read_part) in &mut pairs {
            *part = at.start + part.start..at.start + part.end;
            *read_part = read_at.start + read_part.start..read_at.start + read_part.end;
        }
        pairs
    }

    fn prints(&self, at: &Range<usize>) -> &[Print] {
        self.prints.get(at.clone()).unwrap_or_default()
    }

    fn has_sign(&self, at: &Range<usize>) -> bool {
        self.prints(at).iter().any(|print| print.has_sign)
    }

    fn is_same(&self, at: &Range<usize>, other: &Side<'_, '_>, other_at: &Range<usize>) -> bool {
        let signs = self.prints(at).iter().map(|print| print.signs);
        signs.eq(other.prints(other_at).iter().map(|print| print.signs))
    }

    fn run(&self, at: Range<usize>) -> Run<'t> {
        let mut run = Run::default();
        let blocks = at.filter_map(|at| self.blocks?.get(at));
        run.fill(blocks, self.losses, &mut Vec::new());
        run
    }
}

/// What a character of a run belongs to.
#[derive(Clone, Copy)]
enum Place<'t> {
    /// A text that can have a report.
    Text(V<'t>),
    Sign,
    /// Characters that the source often does not hold, as most lost attributes are not written.
    Attribute,
    Other,
}

enum Step<'t> {
    /// A node, and whether a loss above it stands for it.
    Enter(V<'t>, bool),
    Mark(i32),
    Value(&'t str),
    /// A string of the attributes of a lost node.
    Attribute(&'t str),
}

/// The characters that a tree gives in source order, each with its place.
#[derive(Default)]
struct Run<'t> {
    codes: Vec<i32>,
    places: Vec<Place<'t>>,
    has_sign: bool,
    /// The run has more than [`MAX_LENGTH`] characters and stops there.
    is_full: bool,
}

impl Run<'_> {
    fn clear(&mut self) {
        self.codes.clear();
        self.places.clear();
        self.has_sign = false;
        self.is_full = false;
    }

    fn print(&self) -> Print {
        let (mut codes, mut signs) = (AddrHasher::default(), AddrHasher::default());
        let (mut letters, mut has_letters) = (AddrHasher::default(), false);
        for (&code_at, place) in self.codes.iter().zip(&self.places) {
            let code = usize::try_from(code_at - VERBATIM).unwrap_or_default();
            codes.write_usize(code);
            signs.write_usize(code * 2 + usize::from(matches!(place, Place::Sign)));
            if is_letter(code_at) && !matches!(place, Place::Attribute) {
                letters.write_usize(code);
                has_letters = true;
            }
        }
        Print {
            codes: codes.finish(),
            signs: signs.finish(),
            letters: has_letters.then(|| letters.finish()),
            has_sign: self.has_sign,
        }
    }
}

impl<'t> Walk<'t> for Run<'t> {
    fn push(&mut self, code: i32, place: Place<'t>) {
        if self.codes.len() == MAX_LENGTH {
            self.is_full = true;
            return;
        }
        self.codes.push(code);
        self.places.push(place);
    }

    fn add(&mut self, value: &'t str, place: Place<'t>) {
        self.has_sign |= matches!(place, Place::Sign);
        for c in value.chars() {
            if self.is_full {
                return;
            }
            self.push(code_of(c), place);
        }
    }

    fn is_full(&self) -> bool {
        self.is_full
    }
}

/// What a block gives as far as the lengths of its texts and its first bytes tell.
#[derive(Default, PartialEq, Eq)]
struct Outline<'t> {
    head: [u8; HEAD_LENGTH],
    head_length: usize,
    length: usize,
    /// The signs, each with the bytes in front of it.
    signs: Vec<(usize, &'t str)>,
}

/// Bytes at the start of a block that its outline holds.
const HEAD_LENGTH: usize = 16;

impl<'t> Walk<'t> for Outline<'t> {
    fn push(&mut self, _: i32, _: Place<'t>) {
        self.length += 1;
    }

    fn add(&mut self, value: &'t str, place: Place<'t>) {
        if matches!(place, Place::Sign) {
            self.signs.push((self.length, value));
        }
        let missing = self.head.get_mut(self.head_length..).unwrap_or_default();
        for (place, byte) in missing.iter_mut().zip(value.bytes()) {
            *place = byte;
            self.head_length += 1;
        }
        self.length += value.len();
    }

    fn is_full(&self) -> bool {
        false
    }
}

fn outlines<'t>(blocks: Arr<'t>, losses: &Losses) -> Vec<Outline<'t>> {
    let mut pending = Vec::new();
    let outlines = blocks.iter().map(|block| {
        let mut outline = Outline::default();
        outline.fill([block], losses, &mut pending);
        outline
    });
    outlines.collect()
}

/// The outlines of the blocks with a sign.
fn with_signs<'o, 't>(outlines: &'o [Outline<'t>]) -> impl Iterator<Item = &'o Outline<'t>> {
    let outlines = outlines.iter();
    outlines.filter(|outline| !outline.signs.is_empty())
}

/// The counts of the blocks at both ends that have the same outline.
fn equal_ends(from: &[Outline<'_>], to: &[Outline<'_>]) -> (usize, usize) {
    let start = from.iter().zip(to).take_while(|(a, b)| a == b).count();
    let shortest = from.len().min(to.len()) - start;
    let ends = from.iter().rev().zip(to.iter().rev()).take(shortest);
    (start, ends.take_while(|(a, b)| a == b).count())
}

/// A walk over the characters that a tree gives in source order.
trait Walk<'t> {
    fn push(&mut self, code: i32, place: Place<'t>);

    fn add(&mut self, value: &'t str, place: Place<'t>);

    /// Whether the walk ends here.
    fn is_full(&self) -> bool;

    /// Adds what `nodes`, which are written with `losses`, give.
    fn fill(
        &mut self,
        nodes: impl IntoIterator<Item = V<'t>>,
        losses: &Losses,
        pending: &mut Vec<Step<'t>>,
    ) {
        let steps = nodes.into_iter().map(|node| Step::Enter(node, false));
        pending.clear();
        pending.extend(steps);
        pending.reverse();
        while let Some(step) = pending.pop()
            && !self.is_full()
        {
            match step {
                Step::Mark(code) => self.push(code, Place::Other),
                Step::Value(value) => self.add(value, Place::Other),
                Step::Attribute(value) => self.add(value, Place::Attribute),
                Step::Enter(node, is_covered) => {
                    let from = pending.len();
                    self.enter(node, is_covered, losses, pending);
                    pending.get_mut(from..).unwrap_or_default().reverse();
                }
            }
        }
    }

    /// Adds the characters of `node` itself, and the steps for its content to `steps`.
    fn enter(&mut self, node: V<'t>, is_covered: bool, losses: &Losses, steps: &mut Vec<Step<'t>>) {
        match kind(node) {
            NodeKind::Text => {
                let has_report = is_covered || losses.has(node) || losses.has_field(node, "value");
                let place = if has_report {
                    Place::Other
                } else {
                    Place::Text(node)
                };
                self.add(text(node), place);
            }
            NodeKind::SmartPunctuation => self.add(source(node), Place::Sign),
            NodeKind::Comment => {
                self.push(COMMENT_START, Place::Other);
                self.add(text(node), Place::Other);
            }
            NodeKind::SoftBreak | NodeKind::HardBreak => self.push(LINE_FEED, Place::Other),
            NodeKind::CodeBlock | NodeKind::RawBlock => {
                self.push(VERBATIM, Place::Other);
                push_slots(node, is_covered, losses, steps);
            }
            _ => match atom(node) {
                Some(value) => self.add(value, Place::Other),
                None => push_content(node, is_covered, losses, steps),
            },
        }
        if losses.has(node) {
            push_values(node, steps);
        }
    }
}

/// Whether `code` is an ASCII letter or digit, or stands behind the ASCII ones.
fn is_letter(code: i32) -> bool {
    u32::try_from(code).is_ok_and(|code| {
        code >= 0xc0 || char::from_u32(code).is_some_and(|c| c.is_ascii_alphanumeric())
    })
}

fn code_of(c: char) -> i32 {
    i32::try_from(u32::from(c)).unwrap_or_default()
}

/// What the source holds for a node whose value is no text.
fn atom(node: V<'_>) -> Option<&str> {
    match kind(node) {
        NodeKind::Include => None,
        NodeKind::CitationGroup => s(node, "raw"),
        NodeKind::NonBreakingSpace => Some("\u{a0}"),
        NodeKind::Abbreviation => s(node, "key"),
        _ => s(node, "value"),
    }
}

/// The steps for a node with content, in order.
fn push_content<'t>(node: V<'t>, is_covered: bool, losses: &Losses, steps: &mut Vec<Step<'t>>) {
    let marks = if ends_line(node) {
        (None, Some(LINE_FEED))
    } else if losses.has(node) {
        (None, None)
    } else {
        (Some(WRAPPER_START), Some(WRAPPER_END))
    };
    steps.extend(marks.0.map(Step::Mark));
    push_slots(node, is_covered, losses, steps);
    steps.extend(marks.1.map(Step::Mark));
}

/// The characters of the other values of a lost node. What the writer holds for such a node reads back as text, so that a
/// text beside it would take a sign of these values for its own.
fn push_values<'t>(node: V<'t>, steps: &mut Vec<Step<'t>>) {
    for field in [
        "name", "target", "label", "alt", "href", "src", "tooltip", "key", "format", "attrs",
    ] {
        if let Some(value) = node.get(field) {
            match value.as_str() {
                Some(own) if field != "tooltip" => steps.push(Step::Value(own)),
                Some(own) => push_quoted(Step::Value(own), steps),
                None => push_strings(value, steps),
            }
        }
    }
}

/// The strings in `value`, which are the attributes of a lost node.
fn push_strings<'t>(value: V<'t>, steps: &mut Vec<Step<'t>>) {
    if let Some(own) = value.as_str() {
        push_quoted(Step::Attribute(own), steps);
    }
    for_each_value(value, &mut |_, inner| push_strings(inner, steps));
}

/// Adds `step` with the quotes that its string is written in.
fn push_quoted<'t>(step: Step<'t>, steps: &mut Vec<Step<'t>>) {
    let quote = code_of('"');
    steps.extend([Step::Mark(quote), step, Step::Mark(quote)]);
}

/// Whether the end of `node` ends its line.
fn ends_line(node: V<'_>) -> bool {
    matches!(
        kind(node),
        NodeKind::Paragraph
            | NodeKind::Heading
            | NodeKind::DefinitionTerm
            | NodeKind::CellParagraph
            | NodeKind::Line
            | NodeKind::CitationDefinition
            | NodeKind::SnippetDefinition
    )
}

/// The steps for what the writer wrote of the slots of `node`.
fn push_slots<'t>(node: V<'t>, is_covered: bool, losses: &Losses, steps: &mut Vec<Step<'t>>) {
    let is_lost = losses.has(node);
    // A source form reads back as a node of its own, whose content is no text of the tree.
    if !is_lost && let Some(body) = source_body(node) {
        steps.push(Step::Value(body));
        return;
    }
    // C2-A-175, C2-X-023: these are written as their content, which keeps reports of its own.
    let is_transparent = matches!(
        kind(node),
        NodeKind::SmallCaps | NodeKind::InlineExtension | NodeKind::Ruby
    );
    let is_covered = is_covered || (is_lost && !is_transparent);
    for_each_slot(node, true, &mut |slot, path, _| {
        if !is_written(node, path, losses) {
            return;
        }
        steps.extend(slot.iter().map(|child| Step::Enter(child, is_covered)));
        // C2-A-175: the annotation of a ruby pair stands in parentheses behind its base.
        if kind(node) == NodeKind::RubyPair {
            steps.push(Step::Mark(code_of(if path == "base" { '(' } else { ')' })));
        }
    });
}
