//! The inline pass (C2-I): one content at a time, a scan that emits events,
//! and the builder that turns them into inline nodes.

mod abbr;
mod alt_images;
mod closed_lines;

/// The parser's whole-word abbreviation matches for an importer text run.
pub(crate) fn abbreviation_hits(
    text: &str,
    before: Option<char>,
    after: Option<char>,
    definitions: &[(String, String)],
) -> Vec<abbr::Hit> {
    abbr::find(
        text,
        before,
        after,
        &Terms {
            own: definitions,
            outer: &[],
        },
    )
}
mod atoms;
pub(crate) use atoms::sigil_name;

/// End of a parsed direct-link tail for source-aware lint facts.
pub(crate) fn direct_link_tail_end(text: &str, at: usize) -> Option<usize> {
    atoms::link_tail(text, at, false, &mut Vec::new())
        .or_else(|| atoms::link_tail(text, at, true, &mut Vec::new()))
        .map(|tail| tail.end)
}
/// C2-W-138 uses the source spelling, including escapes consumed by C2-I-013.
pub(crate) fn destination_span(text: &str, value: &str) -> Option<std::ops::Range<usize>> {
    let at = text.find("](")?;
    let mut decoded = String::new();
    for cell in [false, true] {
        decoded.clear();
        if let Some((end, _)) = atoms::link_destination(text, at + 1, cell, &mut decoded, &mut Vec::new())
            && decoded == value
        {
            return Some(at + 2..end);
        }
    }
    None
}

mod build;
mod content;
mod delim;
mod direct;
mod events;
pub(crate) mod label_comments;
mod note_passes;
mod note_record;
mod passes;
mod rest_record;
mod scan;
mod smart;
mod text_memo;
mod token;

/// The bracket behind an inline extension name whose colon is at `i` (C2-I-094).
pub(crate) fn extension_bracket(t: &str, i: usize) -> Option<usize> {
    atoms::extension(t, i)
}

/// A settled inline pair, in byte offsets of the content being scanned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CounterPair {
    pub kind: &'static str,
    pub start: usize,
    pub end: usize,
    pub key: Option<String>,
}

/// The reader's ordinary scan and delimiter pass, stopped before constructing
/// nodes. This keeps the C2-I-118 depth shadow in the writer's flat counter.
pub(crate) fn counter_pairs(lines: &[String]) -> Option<Vec<CounterPair>> {
    if lines.is_empty() {
        return Some(Vec::new());
    }
    let source = lines.join("\n");
    let mut pieces = Vec::with_capacity(lines.len());
    let mut at = 0;
    for line in lines {
        pieces.push(Piece {
            start: at,
            end: at + line.len(),
            join: Join::Line,
        });
        at += line.len() + 1;
    }
    with_resolved_tokens(&source, &pieces, |toks, _| collect_counter_pairs(toks))
}

/// C2-I-061, C2-I-118: visit the actual mark offsets of braced pairs
/// after accounting for the surrounding delimiters and depth cap.
pub(crate) fn braced_pairs(source: &str, mut visit: impl FnMut(usize, usize)) {
    let piece = Piece {
        start: 0,
        end: source.len(),
        join: Join::Line,
    };
    let padding = source.len() - source.trim_start_matches([' ', '\t']).len();
    with_resolved_tokens(source, &[piece], |toks, _| {
        for tok in &toks {
            if let token::K::Open {
                sort: token::Sort::Braced,
                close,
                ..
            } = tok.k
                && let Some(end) = toks.get(close)
            {
                visit(padding + tok.v0 + 1, padding + end.v0);
            }
        }
    });
}

fn line_pieces(source: &str) -> Vec<Piece> {
    let mut at = 0;
    let lines = source.split('\n').map(|line| {
        let start = at;
        let end = start + line.len();
        at = end + 1;
        Piece { start, end, join: Join::Line }
    });
    lines.collect()
}

/// Whether the pair, bare or braced, that the mark at the start of `source` opens runs to its end. `None` where it opens
/// none.
pub(crate) fn leading_pair_is_whole(source: &str) -> Option<bool> {
    with_resolved_tokens(source, &line_pieces(source), |toks, content| {
        let token::K::Open { close, .. } = toks.first()?.k else {
            return None;
        };
        toks.get(close).map(|end| end.v1 == content.text.len())
    })
}

/// C2-I-023 and C2-I-024: byte offsets of actual line comment openers.
/// Scan the entire list so that atoms and escapes can cross fragments.
pub(crate) fn line_comment_openers(source: &str) -> Vec<usize> {
    with_resolved_tokens(source, &line_pieces(source), |toks, content| {
        let mut openers = Vec::new();
        for tok in toks {
            if let token::K::Leaf { node: Node::Comment(c), .. } = tok.k
                && c.form == crate::ast::CommentForm::Line
            {
                // A comment token owns its preceding spaces and tabs.
                let start = content.pos(tok.v0, tok.v1).start();
                if let Some(tail) = source.get(start..) {
                    openers.push(source.len() - tail.trim_start_matches([' ', '\t']).len());
                }
            }
        }
        openers
    })
}

/// C2-I-066, C2-I-070: how long the image at the start of the line `start..end` is, attributes not
/// included.
pub(crate) fn image_len(src: &Source<'_>, start: usize, end: usize) -> Option<usize> {
    let piece = Piece {
        start,
        end,
        join: Join::Line,
    };
    let bufs = scan::Bufs::default();
    with_scanned_tokens(src, &[piece], ContentKind::Paragraph, bufs, |scanned, _, _, _| {
        let first = scanned.toks.first()?;
        let token::K::Leaf { node: Node::Image(_), .. } = first.k else {
            return None;
        };
        (first.v0 == 0).then_some(first.v1)
    })
}

fn with_resolved_tokens<R>(
    source: &str,
    pieces: &[Piece],
    inspect: impl FnOnce(Vec<token::Tok<'_>>, &content::Content<'_, '_>) -> R,
) -> R {
    with_scanned_tokens(&Source::new(source), pieces, ContentKind::Paragraph, scan::Bufs::default(), |scanned, content, env, scratch| {
        let scan::Scanned { mut toks, comments } = scanned;
        let ctx = delim::Ctx {
            t: &content.text,
            comments: &comments,
            cap: env.depth_cap,
        };
        delim::resolve(&mut toks, &ctx, env.arena, &mut scratch.stacks, false);
        inspect(toks, content)
    })
}

/// The scan of one content without definitions, before the delimiter pass.
fn with_scanned_tokens<R>(
    src: &Source<'_>,
    pieces: &[Piece],
    kind: ContentKind,
    scan_bufs: scan::Bufs,
    inspect: impl for<'a> FnOnce(scan::Scanned<'a>, &content::Content<'_, 'a>, &Env<'_, 'a>, &mut Scratch<'a>) -> R,
) -> R {
    let arena = Arena::new();
    let keys = HashSet::new();
    let env = Env {
        src,
        arena: &arena,
        link_keys: Keys {
            own: &keys,
            outer: &[],
        },
        abbreviations: Terms {
            own: &[],
            outer: &[],
        },
        kind,
        hard_breaks: false,
        abbreviation_remaining: None,
        depth_cap: crate::tables::INLINE_DEPTH,
    };
    let mut scratch = Scratch::default();
    scratch.scan = scan_bufs;
    let content = content::Content::new_in(&env, pieces, &mut scratch);
    let scanned = passes::scan(&content, &env, Vec::new(), &mut scratch.scan, 0);
    inspect(scanned, &content, &env, &mut scratch)
}

fn collect_counter_pairs(mut toks: Vec<token::Tok<'_>>) -> Option<Vec<CounterPair>> {
    let mut stack: Vec<(&'static str, usize, Option<String>)> = Vec::new();
    let mut pairs = Vec::new();
    for event in events::Stream::new(&mut toks) {
        match event {
            events::Ev::Enter { kind, v0, .. } => {
                let (name, key) = match kind {
                    token::Kind::Styled("emphasis") => ("emphasis", None),
                    token::Kind::Styled("strong") => ("strong", None),
                    token::Kind::Link(target) => ("link", target.key.clone()),
                    _ => return None,
                };
                stack.push((name, v0, key));
            }
            events::Ev::Exit { v1, .. } => {
                let (kind, start, key) = stack.pop()?;
                pairs.push(CounterPair {
                    kind,
                    start,
                    end: v1,
                    key,
                });
            }
            events::Ev::Leaf { .. }
            | events::Ev::DetachedAttr { .. }
            | events::Ev::Nbsp { .. }
            | events::Ev::CellJoin { .. } => return None,
            events::Ev::Text { .. } | events::Ev::Break { .. } => {}
        }
    }
    if !stack.is_empty() {
        return None;
    }
    pairs.sort_by_key(|p| (p.start, std::cmp::Reverse(p.end)));
    Some(pairs)
}

pub(crate) use atoms::{Angle, Label, angle, code_span, label};
pub(crate) use direct::{Seg, line_segments};

use crate::Arena;
use crate::ast::Node;
use crate::source::Source;
use std::collections::HashSet;

/// How a piece joins the piece before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Join {
    /// A line break of the content (C2-I-003).
    Line,
    /// A continuation row fragment of a table cell (C2-B-184): a space in
    /// text, a line feed inside a node whose value is its source.
    Cell,
}

/// One source span of a content (C2-I-002). The block pass has removed
/// prefixes, markers and leading indent; trailing spaces and tabs are still
/// there and the inline pass drops them (C2-I-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    pub start: usize,
    pub end: usize,
    pub join: Join,
}

/// The leaf a content belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentKind {
    Paragraph,
    Heading,
    Term,
    /// A caption: the first bare `#` is the caption number mark (C2-B-207).
    Caption,
    /// A table cell: padding trimmed at both ends, a backslash at the end is a hard break (C2-I-102).
    Cell,
    /// One line of a line block: leading spaces are content (C2-B-130), `%%` is text (C2-B-144).
    LineBlockLine,
    /// The label of a leaf extension line (C2-B-238) or a snippet value (C2-B-236): leading spaces are content.
    Label,
}

/// What the inline pass needs from the rest of the document.
pub struct InlineEnv<'e, 'a> {
    pub src: &'e Source<'a>,
    /// Where the nodes and the strings that are no slice of the source go.
    pub arena: &'a Arena,
    /// Folded keys of the link definitions of the document (C2-I-072, C2-I-125).
    pub link_keys: &'e HashSet<String>,
    /// Abbreviation terms and expansions, first definition of a term only
    /// (C2-I-098), sorted by term: the matcher binary-searches it.
    pub abbreviations: &'e [(String, String)],
    pub kind: ContentKind,
    /// Inside a hard-break block: every line break is a hard break (C2-A-068).
    pub hard_breaks: bool,
}

/// [`InlineEnv`] with the definitions of the documents around this one kept
/// apart from its own.
pub(crate) struct Env<'e, 'a> {
    pub src: &'e Source<'a>,
    pub arena: &'a Arena,
    pub link_keys: Keys<'e>,
    pub abbreviations: Terms<'e>,
    pub kind: ContentKind,
    pub hard_breaks: bool,
    pub abbreviation_remaining: Option<&'e std::cell::Cell<usize>>,
    /// C2-I-118: the constructs the content may nest; fewer than the cap when
    /// the content is read apart from the constructs open around it.
    pub depth_cap: usize,
}

/// The link keys of each document around one, in no order.
pub(crate) type KeyLayers<'e> = &'e [&'e HashSet<String>];

/// The link keys of a document and of the documents around it, read in
/// place so that a small parse inside a large scope copies none of them.
#[derive(Clone, Copy)]
pub(crate) struct Keys<'e> {
    pub own: &'e HashSet<String>,
    pub outer: KeyLayers<'e>,
}

impl Keys<'_> {
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.own.is_empty() && self.outer.iter().all(|layer| layer.is_empty())
    }

    #[must_use]
    pub(crate) fn contains(&self, key: &str) -> bool {
        self.own.contains(key) || self.outer.iter().any(|layer| layer.contains(key))
    }
}

/// The abbreviations of a document, then those of the documents around it
/// whose term it does not define itself. Both lists are sorted by term.
#[derive(Clone, Copy)]
pub(crate) struct Terms<'e> {
    pub own: &'e [(String, String)],
    pub outer: &'e [(String, String)],
}

impl<'e> Terms<'e> {
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.own.is_empty() && self.outer.is_empty()
    }

    /// The index of `term`: own terms first, the outer ones after them.
    #[must_use]
    pub(crate) fn find(&self, term: &str) -> Option<usize> {
        let by = |(t, _): &(String, String)| t.as_str().cmp(term);
        match self.own.binary_search_by(by) {
            Ok(i) => Some(i),
            Err(_) => self
                .outer
                .binary_search_by(by)
                .ok()
                .map(|j| self.own.len() + j),
        }
    }

    #[must_use]
    pub(crate) fn get(&self, idx: usize) -> Option<&'e (String, String)> {
        match idx.checked_sub(self.own.len()) {
            None => self.own.get(idx),
            Some(j) => self.outer.get(j),
        }
    }
}

/// The buffers of one inline pass, kept for the next content of the document.
#[derive(Default)]
pub struct Scratch<'a> {
    text: String,
    segs: Vec<content::Seg>,
    joins: Vec<(usize, Join)>,
    chars: Vec<usize>,
    toks: Vec<token::Tok<'a>>,
    evs: Vec<events::Ev<'a>>,
    /// Child lists of closed inline frames.
    lists: Vec<Vec<Node<'a>>>,
    /// Text pieces gathered for one text node.
    join: String,
    outs: Vec<smart::Out>,
    frames: Vec<build::Frame<'a>>,
    scan: scan::Bufs,
    stacks: Vec<Vec<delim::Entry>>,
    direct: Vec<direct::Seg>,
    /// Holds the buffers of the thread's spare, returned on drop.
    borrowed: bool,
}

/// A buffer this long is not kept: one huge content must not pin its memory.
const KEEP: usize = 1 << 16;

impl Scratch<'_> {
    fn trim(&mut self) {
        if self.text.capacity() > KEEP
            || self.toks.capacity() > KEEP / 16
            || self.evs.capacity() > KEEP / 16
            || self.direct.capacity() > KEEP / 16
        {
            // Dropped, not returned to the spare.
            self.borrowed = false;
            *self = Self::default();
        }
    }

    /// Takes the buffers of the full pass from the last tree of the thread,
    /// so a tree does not grow them from empty again. Only the full pass
    /// borrows: a tree whose contents all take the direct route pays nothing.
    fn borrow_spare(&mut self) {
        if self.borrowed {
            return;
        }
        self.borrowed = true;
        let _ = SPARE.try_with(|spare| {
            if let Ok(mut spare) = spare.try_borrow_mut() {
                self.exchange(&mut spare);
            }
        });
    }

    /// Whether any buffer is larger than the spare keeps: a tree may grow one
    /// that `trim` does not bound, and the spare outlives the tree.
    fn exceeds_keep(&self) -> bool {
        let cap = KEEP / 16;
        self.text.capacity() > KEEP
            || self.join.capacity() > KEEP
            || self.segs.capacity() > cap
            || self.joins.capacity() > cap
            || self.chars.capacity() > cap
            || self.toks.capacity() > cap
            || self.evs.capacity() > cap
            || self.outs.capacity() > cap
            || self.frames.capacity() > cap
            || self.direct.capacity() > cap
            || self.scan.exceeds(cap)
            || self.lists.len() > cap
            || self.lists.iter().any(|l| l.capacity() > cap)
            || self.stacks.len() > cap
            || self.stacks.iter().any(|l| l.capacity() > cap)
    }

    /// Swaps the buffers with `other`; those typed by the arena are emptied.
    /// Field by field: moving the whole scratch cost more than a small tree saves.
    fn exchange(&mut self, other: &mut Scratch<'_>) {
        use std::mem::{swap, take};
        swap(&mut self.text, &mut other.text);
        swap(&mut self.segs, &mut other.segs);
        swap(&mut self.joins, &mut other.joins);
        swap(&mut self.chars, &mut other.chars);
        swap(&mut self.join, &mut other.join);
        swap(&mut self.outs, &mut other.outs);
        swap(&mut self.scan, &mut other.scan);
        swap(&mut self.stacks, &mut other.stacks);
        let toks = recycle(take(&mut self.toks));
        self.toks = recycle(std::mem::replace(&mut other.toks, toks));
        let evs = recycle(take(&mut self.evs));
        self.evs = recycle(std::mem::replace(&mut other.evs, evs));
        let frames = recycle(take(&mut self.frames));
        self.frames = recycle(std::mem::replace(&mut other.frames, frames));
        let lists = take(&mut self.lists).into_iter().map(recycle).collect();
        self.lists = std::mem::replace(&mut other.lists, lists)
            .into_iter()
            .map(recycle)
            .collect();
    }
}

impl Drop for Scratch<'_> {
    fn drop(&mut self) {
        if !self.borrowed || self.exceeds_keep() {
            return;
        }
        let _ = SPARE.try_with(|spare| {
            if let Ok(mut spare) = spare.try_borrow_mut() {
                self.exchange(&mut spare);
            }
        });
    }
}

thread_local! {
    static SPARE: std::cell::RefCell<Scratch<'static>> = std::cell::RefCell::default();
}

/// An emptied vector with the allocation of `v`: the collect runs in place
/// when `T` and `U` have the same layout, as they do for one type under two
/// lifetimes.
fn recycle<T, U>(mut v: Vec<T>) -> Vec<U> {
    if v.capacity() == 0 {
        return Vec::new();
    }
    v.clear();
    v.into_iter().filter_map(|_| None).collect()
}

/// Parses one content into inline nodes with positions.
#[must_use]
pub fn parse<'a>(
    env: &InlineEnv<'_, 'a>,
    pieces: &[Piece],
    s: &mut Scratch<'a>,
) -> &'a mut [Node<'a>] {
    let env = Env {
        src: env.src,
        arena: env.arena,
        link_keys: Keys {
            own: env.link_keys,
            outer: &[],
        },
        abbreviations: Terms {
            own: env.abbreviations,
            outer: &[],
        },
        kind: env.kind,
        hard_breaks: env.hard_breaks,
        abbreviation_remaining: None,
        depth_cap: crate::tables::INLINE_DEPTH,
    };
    parse_env(&env, pieces, s)
}

/// Parses `text` alone as paragraph content, with no definition in scope.
pub(crate) fn parse_bare<'a>(text: &'a str, arena: &'a crate::Arena) -> &'a mut [Node<'a>] {
    let src = crate::source::Source::new(text);
    let env = InlineEnv {
        src: &src,
        arena,
        link_keys: &std::collections::HashSet::new(),
        abbreviations: &[],
        kind: ContentKind::Paragraph,
        hard_breaks: false,
    };
    let pieces = [Piece {
        start: 0,
        end: text.len(),
        join: Join::Line,
    }];
    parse(&env, &pieces, &mut Scratch::default())
}

/// [`parse`] of an [`Env`].
pub(crate) fn parse_env<'a>(
    env: &Env<'_, 'a>,
    pieces: &[Piece],
    s: &mut Scratch<'a>,
) -> &'a mut [Node<'a>] {
    let out = parse_in(env, pieces, s);
    s.trim();
    out
}

fn parse_in<'a>(env: &Env<'_, 'a>, pieces: &[Piece], s: &mut Scratch<'a>) -> &'a mut [Node<'a>] {
    #[cfg(debug_assertions)]
    let before = env.abbreviation_remaining.map(std::cell::Cell::get);
    match direct::route(env, pieces, &mut s.direct) {
        Ok(nodes) => {
            #[cfg(debug_assertions)]
            {
                let after = env.abbreviation_remaining.map(std::cell::Cell::get);
                if let (Some(remaining), Some(before)) = (env.abbreviation_remaining, before) {
                    remaining.set(before);
                }
                let full = full(env, pieces, s, Known::default());
                assert_eq!(
                    &*nodes, &*full,
                    "direct inline route differs from the full pass"
                );
                if let (Some(remaining), Some(after)) = (env.abbreviation_remaining, after) {
                    remaining.set(after);
                }
            }
            nodes
        }
        Err(known) => {
            let out = full(env, pieces, s, known);
            #[cfg(debug_assertions)]
            {
                let after = env.abbreviation_remaining.map(std::cell::Cell::get);
                if let (Some(remaining), Some(before)) = (env.abbreviation_remaining, before) {
                    remaining.set(before);
                }
                assert_eq!(
                    &*out,
                    &*full(env, pieces, s, Known::default()),
                    "the known plain prefix changes the full pass"
                );
                if let (Some(remaining), Some(after)) = (env.abbreviation_remaining, after) {
                    remaining.set(after);
                }
            }
            out
        }
    }
}

/// The full inline pass (C2-I-004).
fn full<'a>(
    env: &Env<'_, 'a>,
    pieces: &[Piece],
    s: &mut Scratch<'a>,
    known: Known,
) -> &'a mut [Node<'a>] {
    s.borrow_spare();
    let content = content::Content::new_in(env, pieces, s);
    let scan::Scanned { mut toks, comments } = passes::scan(
        &content,
        env,
        std::mem::take(&mut s.toks),
        &mut s.scan,
        known.scan,
    );
    let ctx = delim::Ctx {
        t: &content.text,
        comments: &comments,
        cap: env.depth_cap,
    };
    delim::resolve(
        &mut toks,
        &ctx,
        env.arena,
        &mut s.stacks,
        env.kind == ContentKind::Caption,
    );
    let out = if env.abbreviations.is_empty() && comments.is_empty() {
        build::build(
            &content,
            &ctx,
            env,
            s,
            events::Stream::new(&mut toks),
            &[],
            known.smart,
        )
    } else {
        let mut evs = std::mem::take(&mut s.evs);
        events::from_tokens(&mut toks, &mut evs);
        let next_flow = build::next_flow(ctx.t, &evs);
        let out = build::build(
            &content,
            &ctx,
            env,
            s,
            evs.drain(..),
            &next_flow,
            known.smart,
        );
        s.evs = evs;
        out
    };
    s.toks = toks;
    s.scan.comments = comments;
    content.recycle(s);
    out
}

/// How far the start of a content is known to hold no form, in content
/// offsets: the scan starts its first text run at `scan`, smart typography
/// at `smart`.
#[derive(Clone, Copy, Default)]
struct Known {
    scan: usize,
    smart: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recycle_keeps_the_allocation() {
        let mut v: Vec<token::Tok<'static>> = Vec::with_capacity(64);
        v.push(token::Tok::new(0, 1, token::K::Nbsp));
        let at = v.as_ptr().cast::<u8>();
        let u: Vec<token::Tok<'_>> = recycle(v);
        assert!(u.is_empty());
        assert_eq!(u.capacity(), 64);
        assert_eq!(u.as_ptr().cast::<u8>(), at);
    }

    /// A token for each escape costs an allocation and a merge of its own.
    #[test]
    fn a_long_run_of_escapes_is_one_token() {
        let source_text = format!("a{}b", "\\`".repeat(1000));
        let source = Source::new(&source_text);
        let piece = Piece { start: 0, end: source_text.len(), join: Join::Line };
        let kind = ContentKind::Paragraph;
        let count = with_scanned_tokens(&source, &[piece], kind, scan::Bufs::default(), |scanned, _, _, _| {
            scanned.toks.len()
        });
        assert_eq!(count, 3);
    }

    #[test]
    fn a_tree_starts_with_the_buffers_of_the_last_tree() {
        let src = "{^a {^b {^c {^d {^e {^f^}^}^}^}^}^} and more text\n";
        let arena = crate::Arena::new();
        let _ = crate::parse_resolved_in(src, &crate::RenderOptions::default(), &arena);
        let mut next = Scratch::default();
        next.borrow_spare();
        assert!(next.toks.capacity() > 0);
        assert!(next.frames.capacity() > 0);
        assert!(next.toks.is_empty() && next.frames.is_empty());
    }

    #[test]
    fn the_spare_drops_a_buffer_above_the_cap() {
        let mut big = Scratch::default();
        big.borrow_spare();
        big.segs = Vec::with_capacity(KEEP);
        drop(big);
        let mut next = Scratch::default();
        next.borrow_spare();
        assert!(next.segs.capacity() <= KEEP / 16);
    }
}
