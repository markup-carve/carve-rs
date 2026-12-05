//! Typed lint record access, generated rule programs, and quick prefilter facts.
#![allow(
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]

use super::data_model::{Records, Subject, pick};
use caseless::Caseless;
use regex::{Regex, RegexBuilder};
use std::borrow::Cow;
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

/// A field name of a record, resolved when the model is compiled.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum F {
    Prev,
    Prev2,
    Next,
    Next2,
    LeafHead,
    LeafNext,
    Ancestors,
    AttachedHere,
    Blank,
    Body,
    BodyEnd,
    BodyStart,
    ClosesContainer,
    End,
    Lazy,
    Leaf,
    LeafFirst,
    LeafId,
    LeafStart,
    Number,
    OpenColon,
    OwnCloser,
    QuoteDepth,
    QuoteMarks,
    QuotePrefix,
    RawBody,
    Shape,
    Start,
    Text,
    AfterQuoteMark,
    Attributed,
    Column,
    ImageLine,
    Index,
    ItemOwner,
    LastLine,
    Line,
    MarkColumn,
    OpenerColumn,
    OpenerStart,
    OpenerText,
    Owner,
    Parent,
    PrevType,
    Type,
    ContentColumn,
    MarkerColumn,
    StartLine,
    Width,
    Kind,
    Node,
    AncestorIds,
    Key,
    Value,
    KeyEnd,
    Kept,
    LastKey,
    Semantic,
    SemanticValue,
    Entries,
    EntryTotal,
    Format,
    Columns,
    HeadRows,
    BodyRows,
    FootRows,
    AlignOverlap,
    ValignOverlap,
    Id,
    HeadingText,
    Rendered,
    Xref,
    KeyText,
    Identity,
    Layout,
    SourceFormat,
    Group,
    RowIndex,
    TableAbove,
    TableBelow,
    RawRef,
    Unknown,
    /// Not a field: the fact that the previous line has the same leaf (`prev.leaf_id == leaf_id`).
    PrevSameLeaf,
}

const FIELDS: &[(&str, F)] = &[
    ("prev", F::Prev),
    ("prev2", F::Prev2),
    ("next", F::Next),
    ("next2", F::Next2),
    ("leaf_head", F::LeafHead),
    ("leaf_next", F::LeafNext),
    ("ancestors", F::Ancestors),
    ("ancestor_ids", F::AncestorIds),
    ("key", F::Key),
    ("value", F::Value),
    ("key_end", F::KeyEnd),
    ("kept", F::Kept),
    ("last_key", F::LastKey),
    ("semantic", F::Semantic),
    ("semantic_value", F::SemanticValue),
    ("entries", F::Entries),
    ("entry_total", F::EntryTotal),
    ("format", F::Format),
    ("columns", F::Columns),
    ("head_rows", F::HeadRows),
    ("body_rows", F::BodyRows),
    ("foot_rows", F::FootRows),
    ("align_overlap", F::AlignOverlap),
    ("valign_overlap", F::ValignOverlap),
    ("attached_here", F::AttachedHere),
    ("blank", F::Blank),
    ("body", F::Body),
    ("body_end", F::BodyEnd),
    ("body_start", F::BodyStart),
    ("closes_container", F::ClosesContainer),
    ("end", F::End),
    ("lazy", F::Lazy),
    ("leaf", F::Leaf),
    ("leaf_first", F::LeafFirst),
    ("leaf_id", F::LeafId),
    ("leaf_start", F::LeafStart),
    ("number", F::Number),
    ("open_colon", F::OpenColon),
    ("own_closer", F::OwnCloser),
    ("quote_depth", F::QuoteDepth),
    ("quote_marks", F::QuoteMarks),
    ("quote_prefix", F::QuotePrefix),
    ("raw_body", F::RawBody),
    ("shape", F::Shape),
    ("start", F::Start),
    ("text", F::Text),
    ("after_quote_mark", F::AfterQuoteMark),
    ("attributed", F::Attributed),
    ("column", F::Column),
    ("image_line", F::ImageLine),
    ("index", F::Index),
    ("item_owner", F::ItemOwner),
    ("last_line", F::LastLine),
    ("line", F::Line),
    ("mark_column", F::MarkColumn),
    ("opener_column", F::OpenerColumn),
    ("opener_start", F::OpenerStart),
    ("opener_text", F::OpenerText),
    ("owner", F::Owner),
    ("parent", F::Parent),
    ("prev_type", F::PrevType),
    ("type", F::Type),
    ("node", F::Node),
    ("content_column", F::ContentColumn),
    ("marker_column", F::MarkerColumn),
    ("start_line", F::StartLine),
    ("width", F::Width),
    ("kind", F::Kind),
    ("id", F::Id),
    ("heading_text", F::HeadingText),
    ("rendered", F::Rendered),
    ("xref", F::Xref),
    ("key_text", F::KeyText),
    ("identity", F::Identity),
    ("layout", F::Layout),
    ("source_format", F::SourceFormat),
    ("group", F::Group),
    ("row_index", F::RowIndex),
    ("table_above", F::TableAbove),
    ("table_below", F::TableBelow),
    ("raw_ref", F::RawRef),
];

/// The name of a field, as an AST key when the field reads a node of the tree.
pub(super) fn field_name(id: F) -> &'static str {
    static NAMES: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    let names = NAMES.get_or_init(|| {
        let mut names = vec![""; F::PrevSameLeaf as usize + 1];
        for (name, known) in FIELDS {
            names[*known as usize] = name;
        }
        names
    });
    names.get(id as usize).copied().unwrap_or("")
}

/// One step of a dotted field path.
#[derive(Clone, Copy, Debug)]
pub(super) enum Seg {
    Item,
    Field(F),
    At(usize),
    /// An index counted from the end of a list: `-1` is the last item (C2-W-141).
    AtEnd(usize),
    /// A name no record field has: a key of an AST node (C2-W-140).
    Key(&'static str),
}

pub(super) type Path = Box<[Seg]>;

fn field_id(name: &str) -> F {
    FIELDS
        .iter()
        .find(|(known, _)| *known == name)
        .map_or(F::Unknown, |(_, id)| *id)
}

fn path(text: &str) -> Path {
    text.split('.')
        .enumerate()
        .map(|(at, part)| {
            if at == 0 && part == "item" {
                Seg::Item
            } else if let Ok(index) = part.parse() {
                Seg::At(index)
            } else if let Some(index) = part.strip_prefix('-').and_then(|n| n.parse().ok()) {
                Seg::AtEnd(index)
            } else {
                match field_id(part) {
                    F::Unknown => Seg::Key(Box::leak(part.to_owned().into_boxed_str())),
                    id => Seg::Field(id),
                }
            }
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Cmp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

/// A regex built on first use: a lint call compiles only the patterns its document reaches (carve#6487).
#[derive(Debug)]
pub(super) struct LazyRegex {
    text: Box<str>,
    case_insensitive: bool,
    cell: OnceLock<Regex>,
}

impl LazyRegex {
    fn new(text: String, case_insensitive: bool) -> Self {
        Self {
            text: text.into_boxed_str(),
            case_insensitive,
            cell: OnceLock::new(),
        }
    }
}

impl std::ops::Deref for LazyRegex {
    type Target = Regex;

    #[allow(clippy::expect_used)] // A fixed, valid pattern.
    fn deref(&self) -> &Regex {
        self.cell.get_or_init(|| {
            // Parsed when the model was compiled, so only a size limit can refuse it here; a test
            // builds every pinned pattern. One that cannot be built matches nothing, as a missing one.
            RegexBuilder::new(&self.text)
                .case_insensitive(self.case_insensitive)
                .build()
                .unwrap_or_else(|_| Regex::new(r"[^\s\S]").expect("empty class"))
        })
    }
}

/// The names and capture indices of the named groups of a parsed pattern, as `Regex::capture_names`
/// numbers them.
fn group_names(hir: &regex_syntax::hir::Hir) -> Vec<(&'static str, usize)> {
    fn walk(hir: &regex_syntax::hir::Hir, out: &mut Vec<(&'static str, usize)>) {
        use regex_syntax::hir::HirKind;
        match hir.kind() {
            HirKind::Capture(capture) => {
                if let Some(name) = &capture.name {
                    // The names live as long as the compiled model, which is never dropped.
                    out.push((
                        &*Box::leak(name.to_string().into_boxed_str()),
                        capture.index as usize,
                    ));
                }
                walk(&capture.sub, out);
            }
            HirKind::Repetition(repetition) => walk(&repetition.sub, out),
            HirKind::Concat(items) | HirKind::Alternation(items) => {
                for item in items {
                    walk(item, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(hir, &mut out);
    out.sort_by_key(|&(_, index)| index);
    out
}

/// A compiled pattern of C2-W-142 with the names of its groups.
#[derive(Debug)]
pub(super) struct Pattern {
    pub re: LazyRegex,
    /// The names and capture indices of its named groups.
    pub groups: Vec<(&'static str, usize)>,
    /// For a pattern anchored at the start that cannot match the empty text: the bytes a match starts with.
    pub first: Option<Box<[bool; 256]>>,
    /// For a pattern anchored at the end of the text that cannot match the empty text: the bytes a match ends with.
    last: Option<Box<[bool; 256]>>,
    /// For an alternation whose every branch is anchored at the start or at the end: the bytes a match
    /// starts with at the start and those it ends with at the end.
    edges: Option<Box<Edges>>,
    /// Bytes of which every match holds at least one.
    needs: Option<Box<[bool; 256]>>,
    /// The pattern is `STRIP_QUOTES`, read without the regex engine.
    strip_quotes: bool,
    /// For a top-level alternation without look-around in which some branch has no group: each branch
    /// anchored at the start, with its groups. A span the whole pattern finds is the match of the first
    /// branch that matches at its start, so only that branch's groups need the capture engine.
    pub branches: Option<Branches>,
}

/// The branches of an alternation, each with the names and indices of its groups.
pub(super) type Branches = Vec<(LazyRegex, Vec<(&'static str, usize)>)>;

/// The branches of a top-level alternation without look-around, each anchored at the start, with the
/// names and indices of their groups; none unless some branch has no group.
fn branch_patterns(hir: &regex_syntax::hir::Hir) -> Option<Branches> {
    let regex_syntax::hir::HirKind::Alternation(items) = hir.kind() else {
        return None;
    };
    if !hir.properties().look_set().is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let text = format!("\\A(?:{item})");
        let groups = group_names(&regex_syntax::Parser::new().parse(&text).ok()?);
        out.push((LazyRegex::new(text, false), groups));
    }
    out.iter()
        .any(|(_, groups): &(LazyRegex, Vec<_>)| groups.is_empty())
        .then_some(out)
}

/// The rows' pattern for the content of a line behind its blanks and quote marks: it matches every line
/// text, and its group is what the greedy prefix and the trailing blanks leave.
const STRIP_QUOTES: &str = "^[ \\t]*(?:> [ \\t]*)*(?<c>.*?)[ \\t]*$";

/// The group of `STRIP_QUOTES` in a text without a line break.
fn strip_quotes(text: &str) -> (usize, usize) {
    let bytes = text.as_bytes();
    let blanks = |mut at: usize| {
        while bytes.get(at).is_some_and(|b| matches!(b, b' ' | b'\t')) {
            at += 1;
        }
        at
    };
    let mut start = blanks(0);
    while bytes.get(start) == Some(&b'>') && bytes.get(start + 1) == Some(&b' ') {
        start = blanks(start + 2);
    }
    let end = start + text[start..].trim_end_matches([' ', '\t']).len();
    (start, end)
}

/// What an alternation of start- and end-anchored branches needs at the edges of the text: a branch
/// with a literal next to its anchor gives that literal, any other one its start or end bytes.
#[derive(Debug, Default)]
struct Edges {
    prefixes: Vec<Vec<u8>>,
    suffixes: Vec<Vec<u8>>,
    first: Option<Box<[bool; 256]>>,
    last: Option<Box<[bool; 256]>>,
}

impl Edges {
    fn admit(&self, text: &[u8]) -> bool {
        self.prefixes.iter().any(|prefix| text.starts_with(prefix))
            || self.suffixes.iter().any(|suffix| text.ends_with(suffix))
            || self
                .first
                .as_ref()
                .is_some_and(|set| text.first().is_some_and(|byte| set[usize::from(*byte)]))
            || self
                .last
                .as_ref()
                .is_some_and(|set| text.last().is_some_and(|byte| set[usize::from(*byte)]))
    }

    fn branch(&mut self, hir: &regex_syntax::hir::Hir) -> bool {
        if let Some(prefix) = edge_literal(hir, false) {
            self.prefixes.push(prefix);
            return true;
        }
        if let Some(suffix) = edge_literal(hir, true) {
            self.suffixes.push(suffix);
            return true;
        }
        let mut set = Box::new([false; 256]);
        if anchored_first(hir, &mut set) {
            let first = self.first.get_or_insert_with(|| Box::new([false; 256]));
            first.iter_mut().zip(set.iter()).for_each(|(a, b)| *a |= b);
            return true;
        }
        let mut set = Box::new([false; 256]);
        if anchored_last(hir, &mut set) {
            let last = self.last.get_or_insert_with(|| Box::new([false; 256]));
            last.iter_mut().zip(set.iter()).for_each(|(a, b)| *a |= b);
            return true;
        }
        false
    }
}

/// The literal bytes right after a leading `^` (or right before a trailing `$` when `end`).
fn edge_literal(hir: &regex_syntax::hir::Hir, end: bool) -> Option<Vec<u8>> {
    use regex_syntax::hir::{HirKind, Look};
    let HirKind::Concat(items) = hir.kind() else {
        return match hir.kind() {
            HirKind::Capture(capture) => edge_literal(&capture.sub, end),
            _ => None,
        };
    };
    let anchor = if end { Look::End } else { Look::Start };
    let mut order: Vec<&regex_syntax::hir::Hir> = items.iter().collect();
    if end {
        order.reverse();
    }
    if !matches!(order.first().map(|item| item.kind()), Some(HirKind::Look(look)) if *look == anchor)
    {
        return None;
    }
    let mut literal: Vec<u8> = Vec::new();
    for item in order.iter().skip(1) {
        let HirKind::Literal(bytes) = item.kind() else {
            break;
        };
        if end {
            let mut joined = bytes.0.to_vec();
            joined.extend_from_slice(&literal);
            literal = joined;
        } else {
            literal.extend_from_slice(&bytes.0);
        }
    }
    (!literal.is_empty()).then_some(literal)
}

impl Pattern {
    /// Whether the text can match at all, from its first byte; a quick test before the regex runs.
    pub fn filters(&self) -> bool {
        self.first.is_some() || self.last.is_some() || self.edges.is_some() || self.needs.is_some()
    }

    pub fn may_match(&self, text: &str) -> bool {
        self.first.as_ref().is_none_or(|first| {
            text.as_bytes()
                .first()
                .is_some_and(|byte| first[usize::from(*byte)])
        }) && self.last.as_ref().is_none_or(|last| {
            text.as_bytes()
                .last()
                .is_some_and(|byte| last[usize::from(*byte)])
        }) && self
            .edges
            .as_ref()
            .is_none_or(|edges| edges.admit(text.as_bytes()))
            && self
                .needs
                .as_ref()
                .is_none_or(|needs| text.as_bytes().iter().any(|byte| needs[usize::from(*byte)]))
    }
}

/// Adds the bytes `hir` can start with to `set`; returns whether it can match the empty text.
fn first_bytes(hir: &regex_syntax::hir::Hir, set: &mut [bool; 256]) -> bool {
    use regex_syntax::hir::{Class, HirKind};
    match hir.kind() {
        HirKind::Empty | HirKind::Look(_) => true,
        HirKind::Literal(literal) => {
            if let Some(byte) = literal.0.first() {
                set[usize::from(*byte)] = true;
            }
            literal.0.is_empty()
        }
        HirKind::Class(Class::Unicode(class)) => {
            for range in class.iter() {
                let (from, to) = (u32::from(range.start()), u32::from(range.end()));
                for byte in from.min(0x80)..=to.min(0x7f) {
                    set[byte as usize] = true;
                }
                if to >= 0x80 {
                    set[0x80..].fill(true);
                }
            }
            false
        }
        HirKind::Class(Class::Bytes(class)) => {
            for range in class.iter() {
                set[usize::from(range.start())..=usize::from(range.end())].fill(true);
            }
            false
        }
        HirKind::Repetition(repetition) => first_bytes(&repetition.sub, set) || repetition.min == 0,
        HirKind::Capture(capture) => first_bytes(&capture.sub, set),
        HirKind::Concat(items) => items.iter().all(|item| first_bytes(item, set)),
        HirKind::Alternation(items) => items
            .iter()
            .fold(false, |nullable, item| first_bytes(item, set) || nullable),
    }
}

/// Adds the bytes `hir` can end with to `set`; returns whether it can match the empty text.
fn last_bytes(hir: &regex_syntax::hir::Hir, set: &mut [bool; 256]) -> bool {
    use regex_syntax::hir::HirKind;
    match hir.kind() {
        HirKind::Literal(literal) => {
            if let Some(byte) = literal.0.last() {
                set[usize::from(*byte)] = true;
            }
            literal.0.is_empty()
        }
        HirKind::Repetition(repetition) => last_bytes(&repetition.sub, set) || repetition.min == 0,
        HirKind::Capture(capture) => last_bytes(&capture.sub, set),
        HirKind::Concat(items) => items.iter().rev().all(|item| last_bytes(item, set)),
        HirKind::Alternation(items) => items
            .iter()
            .fold(false, |nullable, item| last_bytes(item, set) || nullable),
        // A class or look ends a match the same way it starts one.
        _ => first_bytes(hir, set),
    }
}

/// The end bytes of a pattern whose every match ends at the end of the text, if it has any.
fn anchored_last(hir: &regex_syntax::hir::Hir, set: &mut [bool; 256]) -> bool {
    use regex_syntax::hir::{HirKind, Look};
    match hir.kind() {
        HirKind::Concat(items)
            if matches!(
                items.last().map(regex_syntax::hir::Hir::kind),
                Some(HirKind::Look(Look::End))
            ) =>
        {
            !items.iter().rev().skip(1).all(|item| last_bytes(item, set))
        }
        HirKind::Capture(capture) => anchored_last(&capture.sub, set),
        HirKind::Alternation(items) => items.iter().all(|item| anchored_last(item, set)),
        _ => false,
    }
}

/// A set of bytes every match of `hir` holds one of, keeping the smallest a concatenation offers.
/// The bytes of a small ASCII class, or `None` for a class too wide to help.
fn class_bytes(class: &regex_syntax::hir::Class) -> Option<Vec<u8>> {
    use regex_syntax::hir::Class;
    let bytes: Vec<u8> = match class {
        Class::Unicode(class) => {
            let mut bytes = Vec::new();
            for range in class.iter() {
                if u32::from(range.end()) >= 0x80 || bytes.len() > 8 {
                    return None;
                }
                bytes.extend(u32::from(range.start()) as u8..=u32::from(range.end()) as u8);
            }
            bytes
        }
        Class::Bytes(class) => class
            .iter()
            .flat_map(|range| range.start()..=range.end())
            .collect(),
    };
    (!bytes.is_empty() && bytes.len() <= 8).then_some(bytes)
}

fn needed_bytes(hir: &regex_syntax::hir::Hir) -> Option<Vec<u8>> {
    use regex_syntax::hir::HirKind;
    match hir.kind() {
        HirKind::Literal(literal) => literal.0.first().map(|byte| vec![*byte]),
        HirKind::Class(class) => class_bytes(class),
        HirKind::Repetition(repetition) if repetition.min > 0 => needed_bytes(&repetition.sub),
        HirKind::Capture(capture) => needed_bytes(&capture.sub),
        HirKind::Concat(items) => items.iter().filter_map(needed_bytes).min_by_key(Vec::len),
        HirKind::Alternation(items) => {
            let mut all = Vec::new();
            for item in items {
                all.extend(needed_bytes(item)?);
            }
            all.sort_unstable();
            all.dedup();
            Some(all)
        }
        _ => None,
    }
}

/// The start bytes of a pattern whose every match begins at the start of the text, if it has any.
fn anchored_first(hir: &regex_syntax::hir::Hir, set: &mut [bool; 256]) -> bool {
    use regex_syntax::hir::{HirKind, Look};
    match hir.kind() {
        HirKind::Concat(items)
            if matches!(
                items.first().map(regex_syntax::hir::Hir::kind),
                Some(HirKind::Look(Look::Start))
            ) =>
        {
            !items.iter().skip(1).all(|item| first_bytes(item, set))
        }
        HirKind::Capture(capture) => anchored_first(&capture.sub, set),
        HirKind::Alternation(items) => items.iter().all(|item| anchored_first(item, set)),
        _ => false,
    }
}

pub(super) fn pattern(text: &str, flags: &str) -> Option<Pattern> {
    let original = text;
    let text = &text.replace("(?<", "(?P<");
    // The regex engine parses with these same defaults, so a pattern it refuses fails here.
    let hir = regex_syntax::ParserBuilder::new()
        .case_insensitive(flags.contains('i'))
        .build()
        .parse(text)
        .ok()?;
    let groups = group_names(&hir);
    let re = LazyRegex::new(text.clone(), flags.contains('i'));
    let hir = Some(hir);
    let mut set = Box::new([false; 256]);
    let first = hir
        .as_ref()
        .filter(|hir| anchored_first(hir, &mut set))
        .map(|_| set);
    let mut end_set = Box::new([false; 256]);
    let last = hir
        .as_ref()
        .filter(|hir| anchored_last(hir, &mut end_set))
        .map(|_| end_set);
    let edges = hir.as_ref().and_then(|hir| {
        let mut edges = Box::<Edges>::default();
        let all = match hir.kind() {
            regex_syntax::hir::HirKind::Alternation(items) => {
                items.iter().all(|item| edges.branch(item))
            }
            // One branch: worth it only for a literal longer than the first or last byte.
            _ => {
                edges.branch(hir)
                    && edges
                        .prefixes
                        .iter()
                        .chain(&edges.suffixes)
                        .any(|lit| lit.len() > 1)
            }
        };
        all.then_some(edges)
    });
    let needs = hir.as_ref().and_then(needed_bytes).map(|bytes| {
        let mut set = Box::new([false; 256]);
        for byte in bytes {
            set[usize::from(byte)] = true;
        }
        set
    });
    let branches = hir
        .as_ref()
        .filter(|_| !groups.is_empty())
        .and_then(branch_patterns);
    Some(Pattern {
        strip_quotes: original == STRIP_QUOTES && flags.is_empty(),
        branches,
        re,
        groups,
        first,
        last,
        edges,
        needs,
    })
}

/// Only the operators that a bucket can decide before reading a full record.
#[derive(Debug)]
pub(super) enum Expr {
    Unknown,
    Lit(Val<'static>),
    Field(Path),
    All(Vec<Self>),
    Any(Vec<Self>),
    Not(Box<Self>),
    Cmp(Cmp, Box<(Self, Self)>),
    In(Box<Self>, Vec<Val<'static>>),
    Contains(Box<(Self, Self)>),
    Starts(Box<(Self, Self)>),
    ShapeIs(&'static str),
    Matches {
        subject: Box<Self>,
        pattern: Option<Pattern>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum LookupOver {
    Block,
    Inline,
    Id,
    Line,
}

#[derive(Debug)]
/// What a bucket of records shares, for deciding tests before any record is read.
pub(super) struct Facts<'k> {
    /// The record's own `type` (block or inline) or `leaf` (line).
    pub kind: &'k str,
    /// The type of the parent of a block.
    pub parent: Option<&'k str>,
    /// The first byte of the record's own `text`, and of a line's `body`; `None` inside is an empty value.
    pub text_first: Option<Option<u8>>,
    pub body_first: Option<Option<u8>>,
    /// Flags of the record, and `PrevSameLeaf` for a line.
    pub flags: &'k [(F, bool)],
    /// Whether a block is the first child of its parent (`index` 0).
    pub first_child: Option<bool>,
    /// Literals the record's own `text` or `body` is known to hold or not.
    pub holds: &'k [(bool, &'static str, bool)],
}

fn own(expr: &Expr) -> Option<F> {
    match expr {
        Expr::Field(path) => match path.as_ref() {
            [Seg::Field(name)] => Some(*name),
            _ => None,
        },
        _ => None,
    }
}

fn parent_type(expr: &Expr) -> bool {
    matches!(expr, Expr::Field(path) if matches!(path.as_ref(), [Seg::Field(F::Parent), Seg::Field(F::Type)]))
}

/// A string literal operand.
fn literal_text(expr: &Expr) -> Option<&str> {
    match expr {
        Expr::Lit(Val::Str(text)) => Some(text),
        _ => None,
    }
}

/// `prev.leaf_id` against `leaf_id`, in either order.
fn prev_same_leaf(args: &(Expr, Expr)) -> bool {
    let is = |expr: &Expr, want: &[F]| match expr {
        Expr::Field(path) => {
            path.len() == want.len()
                && path
                    .iter()
                    .zip(want)
                    .all(|(seg, f)| matches!(seg, Seg::Field(name) if name == f))
        }
        _ => false,
    };
    let prev = [F::Prev, F::LeafId];
    let own = [F::LeafId];
    (is(&args.0, &prev) && is(&args.1, &own)) || (is(&args.0, &own) && is(&args.1, &prev))
}

impl Facts<'_> {
    /// The name the facts give an operand: the record's kind or its parent's type.
    fn name(&self, expr: &Expr, over_line: bool) -> Option<&str> {
        match own(expr) {
            Some(F::Leaf) if over_line => Some(self.kind),
            Some(F::Type) if !over_line => Some(self.kind),
            _ if parent_type(expr) => self.parent,
            _ => None,
        }
    }

    fn first(&self, expr: &Expr) -> Option<(bool, Option<u8>)> {
        match own(expr)? {
            F::Text => self.text_first.map(|first| (false, first)),
            F::Body => self.body_first.map(|first| (true, first)),
            _ => None,
        }
    }

    /// The truth of a primitive test when the facts fix it.
    fn known(&self, expr: &Expr, over_line: bool) -> Option<bool> {
        match expr {
            Expr::Cmp(op, args) => self.compared(*op, args, over_line),
            Expr::In(subject, members) => {
                let name = self.name(subject, over_line)?;
                Some(
                    members
                        .iter()
                        .any(|member| matches!(member, Val::Str(m) if m == name)),
                )
            }
            Expr::Starts(args) => {
                let prefix = literal_text(&args.1)?.as_bytes().first().copied()?;
                let (_, first) = self.first(&args.0)?;
                (first != Some(prefix)).then_some(false)
            }
            Expr::Contains(args) => self.held(&args.0, literal_text(&args.1)?),
            Expr::Matches {
                subject,
                pattern: Some(pattern),
                ..
            } => self.may_start(subject, pattern),
            Expr::Field(_) => self.flag(expr),
            Expr::ShapeIs(name) => self.shape_known(name),
            _ => None,
        }
    }

    fn compared(&self, op: Cmp, args: &(Expr, Expr), over_line: bool) -> Option<bool> {
        let eq = match op {
            Cmp::Eq => true,
            Cmp::Ne => false,
            _ if !over_line && own(&args.0) == Some(F::Index) => {
                return self.index_known(op, &args.1);
            }
            _ => return None,
        };
        if over_line && prev_same_leaf(args) {
            return self
                .flags
                .iter()
                .find(|(flag, _)| *flag == F::PrevSameLeaf)
                .map(|(_, same)| *same == eq);
        }
        if !over_line && own(&args.0) == Some(F::Index) {
            return self.index_known(op, &args.1);
        }
        self.equal(&args.0, literal_text(&args.1)?, over_line)
            .map(|same| same == eq)
    }

    /// A comparison of a block's `index` with a number: index 0 decides every comparison, a later
    /// child only `ge 1` and `gt 0`.
    fn index_known(&self, op: Cmp, limit: &Expr) -> Option<bool> {
        let Expr::Lit(Val::Num(limit)) = *limit else {
            return None;
        };
        if !self.first_child? {
            return match op {
                Cmp::Ge => (limit <= 1).then_some(true),
                Cmp::Gt => (limit <= 0).then_some(true),
                _ => None,
            };
        }
        Some(match op {
            Cmp::Eq => limit == 0,
            Cmp::Ne => limit != 0,
            Cmp::Lt => 0 < limit,
            Cmp::Le => 0 <= limit,
            Cmp::Gt => 0 > limit,
            Cmp::Ge => 0 >= limit,
        })
    }

    /// The shapes a line can only have with a known first byte of its body.
    fn shape_known(&self, name: &str) -> Option<bool> {
        let first = self.body_first?;
        let needed = match name {
            "attribute_line" => b'{',
            "div_bare_run" => b':',
            _ => return None,
        };
        (first != Some(needed)).then_some(false)
    }

    /// Whether an operand equals a literal, when the facts fix it.
    fn equal(&self, subject: &Expr, value: &str, over_line: bool) -> Option<bool> {
        if let Some(name) = self.name(subject, over_line) {
            return Some(name == value);
        }
        let (_, first) = self.first(subject)?;
        (first != value.as_bytes().first().copied()).then_some(false)
    }

    /// False when the first byte of the operand cannot start an anchored pattern.
    fn may_start(&self, subject: &Expr, pattern: &Pattern) -> Option<bool> {
        let (_, first) = self.first(subject)?;
        let set = pattern.first.as_ref()?;
        (!first.is_some_and(|byte| set[usize::from(byte)])).then_some(false)
    }

    fn flag(&self, expr: &Expr) -> Option<bool> {
        let name = own(expr)?;
        self.flags
            .iter()
            .find(|(flag, _)| *flag == name)
            .map(|(_, value)| *value)
    }

    fn held(&self, subject: &Expr, needle: &str) -> Option<bool> {
        let body = match own(subject)? {
            F::Text => false,
            F::Body => true,
            _ => return None,
        };
        self.holds
            .iter()
            .find(|(on_body, text, _)| *on_body == body && *text == needle)
            .map(|(_, _, held)| *held)
    }

    /// Whether the facts make a test false before it reaches anything that leaves state behind (a
    /// match that sets groups, a `let`); such a report entry can be skipped without changing what a
    /// later entry reads.
    pub fn skips(&self, expr: &Expr, over_line: bool) -> bool {
        match expr {
            Expr::All(items) => {
                for item in items {
                    if self.skips(item, over_line) {
                        return true;
                    }
                    if !self.sure(item, over_line) {
                        return false;
                    }
                }
                false
            }
            Expr::Any(items) => items.iter().all(|item| self.skips(item, over_line)),
            Expr::Not(item) => self.sure(item, over_line),
            _ => self.known(expr, over_line) == Some(false),
        }
    }

    /// Whether the facts make a test true without it leaving state behind.
    fn sure(&self, expr: &Expr, over_line: bool) -> bool {
        match expr {
            Expr::All(items) => items.iter().all(|item| self.sure(item, over_line)),
            Expr::Any(items) => {
                for item in items {
                    if self.sure(item, over_line) {
                        return true;
                    }
                    if !self.skips(item, over_line) {
                        return false;
                    }
                }
                false
            }
            Expr::Not(item) => self.skips(item, over_line),
            _ => self.known(expr, over_line) == Some(true),
        }
    }

    /// The truth of a test under the facts, when they decide it.
    pub fn decide(&self, expr: &Expr, over_line: bool) -> Option<bool> {
        match expr {
            Expr::All(items) => {
                let mut all = Some(true);
                for item in items {
                    match self.decide(item, over_line) {
                        Some(false) => return Some(false),
                        None => all = None,
                        Some(true) => {}
                    }
                }
                all
            }
            Expr::Any(items) => {
                let mut any = Some(false);
                for item in items {
                    match self.decide(item, over_line) {
                        Some(true) => return Some(true),
                        None => any = None,
                        Some(false) => {}
                    }
                }
                any
            }
            Expr::Not(item) => self.decide(item, over_line).map(|value| !value),
            _ => self.known(expr, over_line),
        }
    }
}

/// The literals tests read with `contains` on the record's own `text` (false) or `body` (true).
pub(super) fn held_literals(expr: &Expr, out: &mut Vec<(bool, &'static str)>) {
    match expr {
        Expr::All(items) | Expr::Any(items) => {
            for item in items {
                held_literals(item, out);
            }
        }
        Expr::Not(item) => held_literals(item, out),
        Expr::Contains(args) => {
            if let (Some(name @ (F::Text | F::Body)), Expr::Lit(Val::Str(Cow::Borrowed(text)))) =
                (own(&args.0), &args.1)
            {
                let entry = (name == F::Body, *text);
                if !out.contains(&entry) {
                    out.push(entry);
                }
            }
        }
        _ => {}
    }
}

/// `haystack.contains(needle)` for the short literals of the model: the first byte of an ASCII-led
/// needle is found with the `memchr` path of a `char` search, then the rest is compared.
pub(super) fn holds(haystack: &str, needle: &str) -> bool {
    let Some(&lead) = needle.as_bytes().first().filter(|byte| byte.is_ascii()) else {
        return haystack.contains(needle);
    };
    let mut rest = haystack;
    while let Some(at) = rest.find(char::from(lead)) {
        if rest[at..].starts_with(needle) {
            return true;
        }
        rest = &rest[at + 1..];
    }
    false
}

/// The conjuncts of a top-level `all` that are a filtered pattern over a field, by index: tests a
/// record can fail before anything is evaluated (a field reads no `let` and no match).
pub(super) fn quick_tests(when: &Expr) -> Vec<usize> {
    let Expr::All(items) = when else {
        return Vec::new();
    };
    items
        .iter()
        .enumerate()
        .filter_map(|(at, item)| match item {
            Expr::Matches {
                subject,
                pattern: Some(pattern),
                ..
            } if pattern.filters() && matches!(**subject, Expr::Field(_)) => Some(at),
            _ => None,
        })
        .collect()
}

/// Whether a quick prefilter can be moved before later tests without changing match groups.
fn stateless(expr: &Expr) -> bool {
    match expr {
        Expr::Unknown => false,
        Expr::Matches { subject, pattern } => {
            pattern
                .as_ref()
                .is_none_or(|pattern| pattern.groups.is_empty())
                && stateless(subject)
        }
        Expr::All(items) | Expr::Any(items) => items.iter().all(stateless),
        Expr::Not(item) | Expr::In(item, _) => stateless(item),
        Expr::Cmp(_, args) | Expr::Contains(args) | Expr::Starts(args) => {
            stateless(&args.0) && stateless(&args.1)
        }
        Expr::Lit(_) | Expr::Field(_) | Expr::ShapeIs(_) => true,
    }
}

/// For a report entry's test: the quick tests that run before anything stateful, so an entry they
/// fail can be skipped without changing what a later entry reads. `usize::MAX` stands for a test
/// that is itself one filtered `matches`.
pub(super) fn entry_quick_tests(when: &Expr) -> Vec<usize> {
    if quick_test(when) {
        return vec![usize::MAX];
    }
    let Expr::All(items) = when else {
        return Vec::new();
    };
    let mut tests = Vec::new();
    for (at, item) in items.iter().enumerate() {
        if quick_test(item) {
            tests.push(at);
        }
        if !stateless(item) {
            break;
        }
    }
    tests
}

fn quick_test(expr: &Expr) -> bool {
    matches!(expr, Expr::Matches { subject, pattern: Some(pattern), .. }
        if pattern.filters() && matches!(**subject, Expr::Field(_)))
}

/// Whether one of the quick tests of a rule's `when` fails for this record; a rule whose own test
/// fails reports nothing, so these may run first and in any order.
pub(super) fn quick_rejects(
    when: &Expr,
    tests: &[usize],
    records: &Records<'_>,
    subject: &Subject<'_, '_>,
) -> bool {
    tests.iter().any(|&at| {
        let item = match when {
            _ if at == usize::MAX => Some(when),
            Expr::All(items) => items.get(at),
            _ => None,
        };
        let Some(Expr::Matches {
            subject: field,
            pattern: Some(pattern),
            ..
        }) = item
        else {
            return false;
        };
        let Expr::Field(path) = &**field else {
            return false;
        };
        match resolve_path(records, subject, path) {
            Val::Str(text) => !pattern.may_match(&text),
            Val::Id(id) => !pattern.may_match(records.id_text(id)),
            // `matches` of anything but a text is false.
            _ => true,
        }
    })
}

/// A field path of the subject record outside a `some` (where `Item` has no value).
fn resolve_path<'a>(records: &Records<'a>, subject: &Subject<'_, 'a>, path: &[Seg]) -> Val<'a> {
    let mut found = match path.first() {
        Some(Seg::Field(name)) => records.subject_field(subject, *name),
        _ => return Val::Null,
    };
    for seg in path.iter().skip(1) {
        if found.is_null() {
            break;
        }
        found = records.step(&found, seg);
    }
    found
}

/// A value of the model: a literal, a text, or a reference to a record or list of the records.
#[derive(Clone, Debug)]
pub(super) enum Val<'a> {
    Null,
    Bool(bool),
    Num(i64),
    Str(Cow<'a, str>),
    /// The id of a leaf block, by range index; `None` is the empty id of a line without a leaf.
    Id(Option<u32>),
    Line(u32),
    /// The holder of a path, by holder index; `None` is the document.
    Owner(Option<u32>),
    Colon(u32),
    Ancestors(Option<u32>),
    Colons(u32),
    /// A node of the tree or a value inside it that is no scalar, by its handle (C2-W-140).
    Node(u32),
    /// The block or inline record of a range, as `item` of a lookup.
    Rec(u32),
    /// The owner of an attribute record, by index into the attribute table (C2-W-148).
    AttrOwner(u32),
    /// The types and the identities of the blocks that hold a block (C2-W-141).
    BlockAncestors(u32),
    AncestorIds(u32),
    /// The identities of the blocks of a line's `ancestors`, by its leaf (C2-W-150).
    LineAncestorIds(Option<u32>),
    /// An id record, by index into the id records (C2-W-150).
    IdRec(u32),
    /// The source layout entry of a block, by index into the layout entries (C2-L-009).
    Layout(u32),
    /// A list a lookup or the run gives.
    List(std::sync::Arc<[Val<'a>]>),
}

impl Val<'_> {
    pub fn num(value: usize) -> Self {
        Val::Num(value as i64)
    }

    fn is_null(&self) -> bool {
        matches!(self, Val::Null)
    }
}

pub(super) struct Eval<'r, 'a> {
    pub records: &'r Records<'a>,
    pub subject: Subject<'r, 'a>,
    pub line: &'a str,
    pub line_start: usize,
    pub generated_lets: Option<&'static [GeneratedExpr]>,
    pub vars: Vec<Option<Val<'a>>>,
    pub item: Option<Val<'a>>,
    pub spans: Vec<(&'static str, usize, usize)>,
    pub base: usize,
}

pub(super) type GeneratedExpr = for<'r, 'a> fn(&mut Eval<'r, 'a>) -> Val<'a>;

pub(super) struct EntryProgram {
    pub when: Option<GeneratedExpr>,
    pub start: Option<GeneratedExpr>,
    pub end: Option<GeneratedExpr>,
    pub message: u64,
    pub values: &'static [(&'static str, GeneratedExpr)],
}

pub(super) struct EachProgram {
    pub subject: GeneratedExpr,
    pub kind: &'static str,
    pub pattern: &'static str,
    pub strict: bool,
    pub base: GeneratedExpr,
}

pub(super) struct Program {
    pub lets: &'static [GeneratedExpr],
    pub when: Option<GeneratedExpr>,
    pub range_start: Option<GeneratedExpr>,
    pub range_end: Option<GeneratedExpr>,
    pub each: Option<EachProgram>,
    pub entries: &'static [EntryProgram],
    pub prefilter: fn() -> PrefilterBody,
}

pub(super) struct PrefilterEntry {
    pub when: Option<Expr>,
    pub quick: Vec<usize>,
}

pub(super) struct PrefilterBody {
    pub when: Option<Expr>,
    pub quick: Vec<usize>,
    pub entries: Vec<PrefilterEntry>,
    pub each_pattern: Option<Pattern>,
}

pub(super) struct GeneratedLookup {
    pub site: usize,
    pub indexed: bool,
    pub over: &'static str,
    pub types: &'static [&'static str],
    pub key: Option<GeneratedExpr>,
    pub value: Option<GeneratedExpr>,
    pub from: Option<GeneratedExpr>,
    pub field: &'static [Seg],
    pub guard: Option<GeneratedGuard>,
    pub before: bool,
    pub after: bool,
    pub all: bool,
}

pub(super) struct GeneratedGuard {
    pub site: usize,
    pub test: GeneratedExpr,
    pub key: GeneratedExpr,
    pub miss: GeneratedExpr,
    pub context: &'static [GeneratedExpr],
}

#[allow(dead_code, unused_variables)]
mod generated {
    use super::{
        Cmp, EachProgram, EntryProgram, Eval, Expr, GeneratedGuard, GeneratedLookup, PrefilterBody,
        PrefilterEntry, Program, Val, truth,
    };
    include!(concat!(env!("OUT_DIR"), "/lint_rules_gen.rs"));
}

pub(super) use generated::PROGRAMS;

impl<'a> Eval<'_, 'a> {
    pub(super) fn generated_text(&self, value: &Val<'a>) -> Cow<'a, str> {
        self.text(value)
    }
    fn generated_field_path(&self, path: &[Seg]) -> Val<'a> {
        self.resolve(path)
    }

    fn generated_variable(&mut self, index: usize) -> Val<'a> {
        let Some(lets) = self.generated_lets else {
            return Val::Null;
        };
        if self.vars.len() < lets.len() {
            self.vars.resize(lets.len(), None);
        }
        if let Some(Some(value)) = self.vars.get(index) {
            return value.clone();
        }
        let Some(compute) = lets.get(index) else {
            return Val::Null;
        };
        let spans = self.spans.clone();
        let base = self.base;
        let value = compute(self);
        self.spans = spans;
        self.base = base;
        if let Some(slot) = self.vars.get_mut(index) {
            *slot = Some(value.clone());
        }
        value
    }

    fn generated_match(&self, name: &str, end: bool) -> Val<'a> {
        self.spans
            .iter()
            .find(|(known, _, _)| *known == name)
            .map_or(Val::Null, |(_, start, stop)| {
                Val::num(self.base + if end { *stop } else { *start })
            })
    }

    fn generated_compare(&self, op: &str, left: Val<'a>, right: Val<'a>) -> Val<'a> {
        let answer = match op {
            "eq" => self.same(&left, &right),
            "ne" => !self.same(&left, &right),
            _ if left.is_null() || right.is_null() => false,
            _ => {
                let (left, right) = (self.number(&left), self.number(&right));
                match op {
                    "lt" => left < right,
                    "le" => left <= right,
                    "gt" => left > right,
                    "ge" => left >= right,
                    _ => false,
                }
            }
        };
        Val::Bool(answer)
    }

    fn generated_in(&self, subject: Val<'a>, members: &[Val<'static>]) -> Val<'a> {
        Val::Bool(members.iter().any(|member| self.same(&subject, member)))
    }

    fn generated_binary(&mut self, op: &str, left: GeneratedExpr, right: GeneratedExpr) -> Val<'a> {
        let a = left(self);
        let b = right(self);
        match op {
            "contains" => Val::Bool(self.generated_contains(&a, &b)),
            "starts" => Val::Bool(
                self.str_of(&a)
                    .zip(self.str_of(&b))
                    .is_some_and(|(text, prefix)| text.starts_with(prefix)),
            ),
            "sub" => {
                if a.is_null() || b.is_null() {
                    Val::Null
                } else {
                    Val::Num(self.number(&a) - self.number(&b))
                }
            }
            "index_of" => self.generated_index_of(&a, &b),
            "nth" => {
                let at = self.number(&b);
                let len = self.records.list_len(&a) as i64;
                let at = if at < 0 { len + at } else { at };
                if at < 0 {
                    Val::Null
                } else {
                    self.records.list_item(&a, at as usize)
                }
            }
            "join" => self.generated_join(&a, &b),
            "column" => {
                if a.is_null() {
                    Val::Null
                } else {
                    Val::num(self.records.column_at(
                        self.number(&a).max(0) as usize,
                        self.number(&b).max(0) as usize,
                    ))
                }
            }
            "extend_left" | "skip_right" => self.generated_shift(op == "extend_left", &a, &b),
            _ => unreachable!("build validates generated binary operator"),
        }
    }

    fn generated_contains(&self, haystack: &Val<'a>, needle: &Val<'a>) -> bool {
        if let Val::Ancestors(leaf) = haystack {
            return self.str_of(needle).is_some_and(|text| {
                matches!(needle, Val::Str(_))
                    && self.records.ancestors(*leaf).any(|kind| kind == text)
            });
        }
        if self.records.is_list(haystack) {
            return (0..self.records.list_len(haystack))
                .any(|at| self.same(&self.records.list_item(haystack, at), needle));
        }
        self.str_of(haystack)
            .zip(self.str_of(needle))
            .is_some_and(|(text, sought)| holds(text, sought))
    }

    fn generated_index_of(&self, haystack: &Val<'a>, needle: &Val<'a>) -> Val<'a> {
        if self.records.is_list(haystack) {
            Val::Num(
                (0..self.records.list_len(haystack))
                    .find(|&at| self.same(&self.records.list_item(haystack, at), needle))
                    .map_or(-1, |at| at as i64),
            )
        } else {
            Val::Num(
                self.text(haystack)
                    .find(self.text(needle).as_ref())
                    .map_or(-1, |at| at as i64),
            )
        }
    }

    fn generated_join(&self, list: &Val<'a>, glue: &Val<'a>) -> Val<'a> {
        let glue = self.text(glue);
        let mut out = String::new();
        for at in 0..self.records.list_len(list) {
            if at > 0 {
                out.push_str(&glue);
            }
            out.push_str(&self.text(&self.records.list_item(list, at)));
        }
        Val::Str(Cow::Owned(out))
    }

    fn generated_shift(&self, left: bool, position: &Val<'a>, chars: &Val<'a>) -> Val<'a> {
        let mut at = self.number(position).max(0) as usize;
        let chars = self.text(chars);
        let bytes = self.line.as_bytes();
        if left {
            while at > self.line_start
                && bytes
                    .get(at - self.line_start - 1)
                    .is_some_and(|byte| chars.as_bytes().contains(byte))
            {
                at -= 1;
            }
        } else {
            while bytes
                .get(at.saturating_sub(self.line_start))
                .is_some_and(|byte| chars.as_bytes().contains(byte))
            {
                at += 1;
            }
        }
        Val::num(at)
    }

    fn generated_unary(&mut self, op: &str, arg: GeneratedExpr) -> Val<'a> {
        let value = arg(self);
        match op {
            "len" => match value {
                Val::Str(_) => Val::num(self.str_of(&value).map_or(0, str::len)),
                Val::Null => Val::Null,
                list => Val::num(self.records.list_len(&list)),
            },
            "trim_end" => Val::Str(match self.text(&value) {
                Cow::Borrowed(s) => Cow::Borrowed(s.trim_end_matches([' ', '\t'])),
                Cow::Owned(s) => Cow::Owned(s.trim_end_matches([' ', '\t']).to_owned()),
            }),
            "words" => Val::Str(Cow::Owned(self.text(&value).replace('_', " "))),
            "text_from" => {
                let from = self.number(&value).max(0) as usize;
                Val::Str(Cow::Borrowed(
                    self.line
                        .get(from.saturating_sub(self.line_start)..)
                        .unwrap_or("")
                        .trim_end_matches([' ', '\t']),
                ))
            }
            "json_escape" => {
                let quoted = serde_json::to_string(&*self.text(&value)).unwrap_or_default();
                Val::Str(Cow::Owned(quoted[1..quoted.len() - 1].to_owned()))
            }
            "lower" | "nfc" | "fold" | "fold_space" | "percent_decode" => {
                self.generated_text_unary(op, &value)
            }
            "attribute_line" => Val::Bool(super::lines::valid_attribute_line(&self.text(&value))),
            "quoted_list" | "plain_list" => {
                self.generated_english_list(&value, op == "quoted_list")
            }
            _ => unreachable!("build validates generated unary operator"),
        }
    }

    fn generated_text_unary(&self, op: &str, value: &Val<'a>) -> Val<'a> {
        let text = self.text(value);
        let result = match op {
            "lower" => text.to_lowercase(),
            "nfc" => text.nfc().collect(),
            "fold" => text.nfc().default_case_fold().nfc().collect(),
            "fold_space" => fold_space_text(&text),
            "percent_decode" => percent_decode(&text).unwrap_or_else(|| text.into_owned()),
            _ => unreachable!("build validates generated text operator"),
        };
        Val::Str(Cow::Owned(result))
    }

    fn generated_english_list(&self, list: &Val<'a>, quoted: bool) -> Val<'a> {
        let len = self.records.list_len(list);
        let mut out = String::new();
        for at in 0..len {
            if at > 0 {
                out.push_str(if at + 1 == len {
                    if len == 2 { " and " } else { ", and " }
                } else {
                    ", "
                });
            }
            if quoted {
                out.push('"');
            }
            out.push_str(&self.text(&self.records.list_item(list, at)));
            if quoted {
                out.push('"');
            }
        }
        Val::Str(Cow::Owned(out))
    }

    fn generated_sequence(&mut self, op: &str, args: &[GeneratedExpr]) -> Val<'a> {
        match op {
            "add" => {
                let mut sum = 0;
                for arg in args {
                    let value = arg(self);
                    if value.is_null() {
                        return Val::Null;
                    }
                    sum += self.number(&value);
                }
                Val::Num(sum)
            }
            "concat" => {
                let mut out = String::new();
                for arg in args {
                    let value = arg(self);
                    out.push_str(&self.text(&value));
                }
                Val::Str(Cow::Owned(out))
            }
            _ => unreachable!("build validates generated sequence operator"),
        }
    }

    fn generated_slice(
        &mut self,
        text: GeneratedExpr,
        from: GeneratedExpr,
        to: Option<GeneratedExpr>,
    ) -> Val<'a> {
        let text = text(self);
        let text = self.text(&text);
        let from = from(self);
        let from = self.number(&from).max(0) as usize;
        let to = match to {
            Some(to) => {
                let value = to(self);
                self.number(&value).max(0) as usize
            }
            None => text.len(),
        };
        let range = from.min(text.len())..to.min(text.len());
        Val::Str(match text {
            Cow::Borrowed(s) => Cow::Borrowed(s.get(range).unwrap_or("")),
            Cow::Owned(s) => Cow::Owned(s.get(range).unwrap_or("").to_owned()),
        })
    }

    fn generated_scan(
        &mut self,
        op: &str,
        list: GeneratedExpr,
        test: GeneratedExpr,
        from: u64,
        field: &[Seg],
    ) -> Val<'a> {
        let list = list(self);
        let before = self.item.take();
        let mut count = 0;
        let mut found = Val::Null;
        for at in from as usize..self.records.list_len(&list) {
            self.item = Some(self.records.list_item(&list, at));
            if truth(&test(self)) {
                count += 1;
                found = self.item.clone().unwrap_or(Val::Null);
                if op != "count" {
                    break;
                }
            }
        }
        self.item = before;
        match op {
            "some" => Val::Bool(count > 0),
            "count" => Val::num(count),
            "find" => {
                if field.is_empty() {
                    found
                } else {
                    resolve_from(self.records, found, field)
                }
            }
            _ => unreachable!("build validates generated scan operator"),
        }
    }

    fn generated_run(&self, name: &str) -> Val<'a> {
        match name {
            "extensions" => self.records.extensions(),
            "id_extensions" => self.records.id_extensions(),
            _ => Val::Null,
        }
    }

    fn generated_matches(
        &mut self,
        subject: GeneratedExpr,
        pattern: &Pattern,
        base: Option<&[Seg]>,
    ) -> Val<'a> {
        let value = subject(self);
        let Some(haystack) = self.str_of(&value) else {
            return Val::Bool(false);
        };
        if pattern.strip_quotes && !haystack.contains('\n') {
            let (start, end) = strip_quotes(haystack);
            self.spans.clear();
            self.spans
                .extend(pattern.groups.iter().map(|&(name, _)| (name, start, end)));
            self.base = base.map_or(0, |path| self.number(&self.resolve(path)).max(0) as usize);
            return Val::Bool(true);
        }
        if !pattern.may_match(haystack) {
            return Val::Bool(false);
        }
        let found = pattern.re.is_match(haystack);
        if pattern.groups.is_empty() || !found {
            return Val::Bool(found);
        }
        let Some(found) = pattern.re.captures(haystack) else {
            return Val::Bool(false);
        };
        self.spans.clear();
        for &(name, index) in &pattern.groups {
            if let Some(span) = found.get(index) {
                self.spans.push((name, span.start(), span.end()));
            }
        }
        self.base = base.map_or(0, |path| self.number(&self.resolve(path)).max(0) as usize);
        Val::Bool(true)
    }

    fn generated_lookup(&mut self, lookup: GeneratedLookup) -> Val<'a> {
        let over = match lookup.over {
            "inline" => LookupOver::Inline,
            "id" => LookupOver::Id,
            "line" => LookupOver::Line,
            _ => LookupOver::Block,
        };
        let sought = lookup.value.map_or(Val::Null, |value| value(self));
        let key = self.key_of(&sought);
        if let Some(guard) = &lookup.guard {
            let miss = (guard.miss)(self);
            if key != self.key_of(&miss) {
                return self.generated_guarded_lookup(&lookup, guard, over, &key);
            }
        }
        if lookup.indexed {
            self.generated_indexed_lookup(&lookup, over, &key, lookup.field)
        } else {
            self.generated_scan_lookup(&lookup, over, &key, lookup.field)
        }
    }

    fn generated_lookup_record(over: LookupOver, at: u32) -> Val<'a> {
        match over {
            LookupOver::Block | LookupOver::Inline => Val::Rec(at),
            LookupOver::Id => Val::IdRec(at),
            LookupOver::Line => Val::Line(at),
        }
    }

    fn generated_indexed_lookup(
        &mut self,
        lookup: &GeneratedLookup,
        over: LookupOver,
        key: &LookupKey,
        field: &[Seg],
    ) -> Val<'a> {
        self.build_generated_index(lookup.site, over, lookup.types, lookup.key);
        if lookup.all {
            return Val::List(
                self.records
                    .lookup_all(lookup.site, key)
                    .into_iter()
                    .map(|at| {
                        resolve_from(self.records, Self::generated_lookup_record(over, at), field)
                    })
                    .collect::<Vec<_>>()
                    .into(),
            );
        }
        let (start, side) = self.generated_lookup_place(lookup);
        self.records
            .lookup_at(lookup.site, key, start, side)
            .map_or(Val::Null, |at| {
                resolve_from(self.records, Self::generated_lookup_record(over, at), field)
            })
    }

    fn build_generated_index(
        &mut self,
        site: usize,
        over: LookupOver,
        types: &[&str],
        key: Option<GeneratedExpr>,
    ) {
        if !self.records.has_lookup(site) {
            let saved_item = self.item.take();
            let saved_spans = std::mem::take(&mut self.spans);
            let mut index = LookupIndex::default();
            for (at, start) in self.records.lookup_records(over, types) {
                self.item = Some(Self::generated_lookup_record(over, at));
                let value = key.map_or(Val::Null, |key| key(self));
                index
                    .keys
                    .entry(self.key_of(&value))
                    .or_default()
                    .push((start, at));
            }
            self.item = saved_item;
            self.spans = saved_spans;
            self.records.store_lookup(site, index);
        }
    }

    fn generated_guarded_lookup(
        &mut self,
        lookup: &GeneratedLookup,
        guard: &GeneratedGuard,
        over: LookupOver,
        key: &LookupKey,
    ) -> Val<'a> {
        self.build_generated_index(guard.site, over, lookup.types, Some(guard.key));
        let context = guard
            .context
            .iter()
            .map(|part| {
                let value = part(self);
                matches!(value, Val::Null | Val::Bool(_) | Val::Num(_) | Val::Str(_))
                    .then(|| LookupKey::of(&value))
            })
            .collect::<Option<Vec<_>>>();
        let memo = context.map(|tag| (guard.site, key.clone(), tag));
        let cached = memo
            .as_ref()
            .and_then(|tag| self.records.guarded_found(tag));
        let found =
            cached.unwrap_or_else(|| self.generated_guarded_candidates(guard, over, key, memo));
        if lookup.all {
            return Val::List(
                found
                    .iter()
                    .map(|&(_, at)| {
                        resolve_from(
                            self.records,
                            Self::generated_lookup_record(over, at),
                            lookup.field,
                        )
                    })
                    .collect::<Vec<_>>()
                    .into(),
            );
        }
        let (start, side) = self.generated_lookup_place(lookup);
        pick(&found, start, side).map_or(Val::Null, |at| {
            resolve_from(
                self.records,
                Self::generated_lookup_record(over, at),
                lookup.field,
            )
        })
    }

    fn generated_guarded_candidates(
        &mut self,
        guard: &GeneratedGuard,
        over: LookupOver,
        key: &LookupKey,
        memo: Option<(usize, LookupKey, Vec<LookupKey>)>,
    ) -> Vec<(usize, u32)> {
        let saved_item = self.item.take();
        let mut found = self.records.lookup_list(guard.site, key);
        found.retain(|&(_, at)| {
            self.item = Some(Self::generated_lookup_record(over, at));
            truth(&(guard.test)(self))
        });
        self.item = saved_item;
        if let Some(tag) = memo {
            self.records.store_guarded(tag, found.clone());
        }
        found
    }

    fn generated_scan_lookup(
        &mut self,
        lookup: &GeneratedLookup,
        over: LookupOver,
        key: &LookupKey,
        field: &[Seg],
    ) -> Val<'a> {
        let saved_item = self.item.take();
        let saved_spans = self.spans.clone();
        let mut found = Vec::new();
        for (at, start) in self.records.lookup_records(over, lookup.types) {
            self.item = Some(Self::generated_lookup_record(over, at));
            let value = lookup.key.map_or(Val::Null, |key| key(self));
            if self.key_of(&value) == *key {
                found.push((start, at));
            }
        }
        self.item = saved_item;
        self.spans = saved_spans;
        if lookup.all {
            return Val::List(
                found
                    .into_iter()
                    .map(|(_, at)| {
                        resolve_from(self.records, Self::generated_lookup_record(over, at), field)
                    })
                    .collect::<Vec<_>>()
                    .into(),
            );
        }
        let (start, side) = self.generated_lookup_place(lookup);
        pick(&found, start, side).map_or(Val::Null, |at| {
            resolve_from(self.records, Self::generated_lookup_record(over, at), field)
        })
    }

    fn generated_lookup_place(&mut self, lookup: &GeneratedLookup) -> (usize, i8) {
        let from = match lookup.from {
            Some(from) => from(self),
            None => self.records.subject_field(&self.subject, F::Start),
        };
        let start = self.number(&from).max(0) as usize;
        let side = if lookup.before {
            -1
        } else {
            i8::from(lookup.after)
        };
        (start, side)
    }
}

pub(super) fn truth(value: &Val<'_>) -> bool {
    match value {
        Val::Null => false,
        Val::Bool(b) => *b,
        Val::Num(n) => *n != 0,
        Val::Str(s) => !s.is_empty(),
        Val::Id(id) => id.is_some(),
        _ => true,
    }
}

fn fold_space_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pending = false;
    for ch in text.chars() {
        if matches!(ch, ' ' | '\t' | '\n' | '\r') {
            pending = !out.is_empty();
        } else {
            if pending {
                out.push(' ');
                pending = false;
            }
            out.push(ch);
        }
    }
    out
}

impl<'a> Eval<'_, 'a> {
    fn text(&self, value: &Val<'a>) -> Cow<'a, str> {
        match value {
            Val::Str(s) => s.clone(),
            Val::Num(n) => Cow::Owned(n.to_string()),
            Val::Bool(b) => Cow::Borrowed(if *b { "true" } else { "false" }),
            Val::Id(id) => Cow::Borrowed(self.records.id_text(*id)),
            _ => Cow::Borrowed(""),
        }
    }

    /// The text of a value that is a string in the model: a text or a leaf id.
    fn str_of<'v>(&self, value: &'v Val<'a>) -> Option<&'v str> {
        match value {
            Val::Str(s) => Some(s),
            Val::Id(id) => Some(self.records.id_text(*id)),
            _ => None,
        }
    }

    fn number(&self, value: &Val<'a>) -> i64 {
        match value {
            Val::Num(n) => *n,
            Val::Bool(b) => i64::from(*b),
            Val::Str(s) => s.parse().unwrap_or(0),
            Val::Id(id) => self.records.id_text(*id).parse().unwrap_or(0),
            _ => 0,
        }
    }

    fn same(&self, left: &Val<'a>, right: &Val<'a>) -> bool {
        match (left, right) {
            (Val::Null, Val::Null) => true,
            (Val::Bool(a), Val::Bool(b)) => a == b,
            (Val::Num(a), Val::Num(b)) => a == b,
            (Val::Str(a), Val::Str(b)) => a == b,
            (Val::Id(id), Val::Str(s)) | (Val::Str(s), Val::Id(id)) => {
                self.records.id_text(*id) == s.as_ref()
            }
            (Val::Line(a), Val::Line(b)) | (Val::Colon(a), Val::Colon(b)) => a == b,
            (Val::Owner(a), Val::Owner(b)) | (Val::Id(a), Val::Id(b)) => a == b,
            _ => false,
        }
    }

    fn resolve(&self, path: &[Seg]) -> Val<'a> {
        let mut found = match path.first() {
            Some(Seg::Item) => self.item.clone().unwrap_or(Val::Null),
            Some(Seg::Field(name)) => self.records.subject_field(&self.subject, *name),
            _ => Val::Null,
        };
        for seg in path.iter().skip(1) {
            if found.is_null() {
                break;
            }
            found = self.records.step(&found, seg);
        }
        found
    }

    fn key_of(&self, value: &Val<'a>) -> LookupKey {
        match value {
            Val::Id(id) => LookupKey::Str(self.records.id_text(*id).to_owned()),
            _ => LookupKey::of(value),
        }
    }
}

/// A key of a lookup, owned so the index outlives the values it was built from.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(super) enum LookupKey {
    Null,
    Bool(bool),
    Num(i64),
    Str(String),
}

impl LookupKey {
    fn of(value: &Val<'_>) -> Self {
        match value {
            Val::Bool(b) => Self::Bool(*b),
            Val::Num(n) => Self::Num(*n),
            Val::Str(text) => Self::Str(text.to_string()),
            _ => Self::Null,
        }
    }
}

/// The index of one lookup for one call: the starts and records per key, and for `before` those of
/// every record, each in document order.
#[derive(Default, Debug)]
pub(super) struct LookupIndex {
    pub keys: std::collections::HashMap<LookupKey, Vec<(usize, u32)>>,
}

/// The index site of a lookup: one per kind of records, types and key, numbered as the model compiles.
/// A key that reads anything but its `item` is the rule's own, so it gets a site of its own.
fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let hex = text.get(at + 1..at + 3)?;
            out.push(
                u8::from_str_radix(hex, 16)
                    .ok()
                    .filter(|_| hex.bytes().all(|b| b.is_ascii_hexdigit()))?,
            );
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn resolve_from<'a>(records: &Records<'a>, mut found: Val<'a>, path: &[Seg]) -> Val<'a> {
    for seg in path {
        if found.is_null() {
            break;
        }
        found = records.step(&found, seg);
    }
    found
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::{STRIP_QUOTES, pattern, strip_quotes};
    use regex::Regex;
    use serde_json::Value;

    fn capture_groups(re: &Regex) -> Vec<(String, usize)> {
        re.capture_names()
            .enumerate()
            .filter_map(|(index, name)| name.map(|name| (name.to_owned(), index)))
            .collect()
    }

    fn owned(groups: &[(&str, usize)]) -> Vec<(String, usize)> {
        groups
            .iter()
            .map(|&(name, index)| (name.to_owned(), index))
            .collect()
    }

    #[test]
    fn every_pinned_pattern_builds_with_the_groups_its_parse_names() {
        fn walk<'a>(value: &'a Value, out: &mut Vec<(&'a str, &'a str)>) {
            match value {
                Value::Object(map) => {
                    for (key, item) in map {
                        if key == "matches"
                            && let Some(text) = item.get(1).and_then(Value::as_str)
                        {
                            out.push((text, item.get(2).and_then(Value::as_str).unwrap_or("")));
                        }
                        walk(item, out);
                    }
                }
                Value::Array(items) => items.iter().for_each(|item| walk(item, out)),
                _ => {}
            }
        }
        let model: Value =
            serde_json::from_str(include_str!("../../spec-data/lint-model.json")).expect("model");
        let mut found = Vec::new();
        walk(&model, &mut found);
        assert!(found.len() > 100, "{}", found.len());
        for (text, flags) in found {
            let compiled = pattern(text, flags).expect(text);
            let built = regex::RegexBuilder::new(&text.replace("(?<", "(?P<"))
                .case_insensitive(flags.contains('i'))
                .build()
                .expect(text);
            assert_eq!(compiled.re.as_str(), built.as_str());
            assert_eq!(owned(&compiled.groups), capture_groups(&built), "{text}");
            for (re, groups) in compiled.branches.iter().flatten() {
                assert_eq!(owned(groups), capture_groups(re), "{text}");
            }
        }
    }

    #[test]
    fn branches_give_the_groups_the_whole_pattern_gives() {
        let text = r"(?<link>\[[^\]\n]+\][ \t]+\((?<dest>[^)\n]*)\))|\[[^\]\n]+\][ \t]+\([^)\n]*|\[[^\]\n]*";
        let compiled = pattern(text, "").expect("pattern");
        let branches = compiled.branches.as_ref().expect("branches");
        let parts = ["[", "]", "a", " ", "(", ")", "\t", "[a] ("];
        let mut inputs = vec![String::new()];
        for _ in 0..5 {
            inputs = inputs
                .iter()
                .flat_map(|head| parts.iter().map(move |part| format!("{head}{part}")))
                .collect();
        }
        for input in &inputs {
            let whole: Vec<Vec<Option<(usize, usize)>>> = compiled
                .re
                .captures_iter(input)
                .map(|caps| {
                    compiled
                        .groups
                        .iter()
                        .map(|&(_, index)| caps.get(index).map(|m| (m.start(), m.end())))
                        .collect()
                })
                .collect();
            let split: Vec<Vec<Option<(usize, usize)>>> = compiled
                .re
                .find_iter(input)
                .map(|found| {
                    let span = found.as_str();
                    let (re, groups) = branches
                        .iter()
                        .find(|(re, _)| re.is_match(span))
                        .expect("a branch");
                    let caps = re.captures(span);
                    compiled
                        .groups
                        .iter()
                        .map(|&(name, _)| {
                            let index = groups.iter().find(|(own, _)| *own == name)?.1;
                            let group = caps.as_ref()?.get(index)?;
                            Some((found.start() + group.start(), found.start() + group.end()))
                        })
                        .collect()
                })
                .collect();
            assert_eq!(whole, split, "{input:?}");
        }
        assert_eq!(inputs.len(), 32_768);
    }

    #[test]
    fn strip_quotes_reads_the_group_the_regex_reads() {
        let re = pattern(STRIP_QUOTES, "").expect("pattern").re;
        let parts = [
            "", " ", "\t", ">", "> ", ">\t", ":", "a", " >", "x ", "\u{e9}", "\0",
        ];
        let mut checked = 0;
        for a in parts {
            for b in parts {
                for c in parts {
                    for d in parts {
                        let text = format!("{a}{b}{c}{d}");
                        let found = re.captures(&text).and_then(|caps| caps.get(1));
                        let expected = found.map(|group| (group.start(), group.end()));
                        assert_eq!(Some(strip_quotes(&text)), expected, "{text:?}");
                        checked += 1;
                    }
                }
            }
        }
        assert_eq!(checked, 12 * 12 * 12 * 12);
    }
}
