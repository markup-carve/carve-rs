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
    AttributeScanText,
    TemplateText,
    GlobSlash,
    UnformedBracketPairEnds,
    HasAttrs,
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
    ("attribute_scan_text", F::AttributeScanText),
    ("template_text", F::TemplateText),
    ("glob_slash", F::GlobSlash),
    ("unformed_bracket_pair_ends", F::UnformedBracketPairEnds),
    ("has_attrs", F::HasAttrs),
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
    /// The name of the one named group when it is the whole pattern: its span is the match's.
    whole: Option<&'static str>,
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
    let whole = hir.as_ref().and_then(|hir| whole_group(hir, &groups));
    Some(Pattern {
        whole,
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

include!("data_runtime_parts/prefilter_values.rs");
include!("data_runtime_parts/generated_eval.rs");
include!("data_runtime_parts/pattern_matches.rs");
include!("data_runtime_parts/evaluation.rs");
