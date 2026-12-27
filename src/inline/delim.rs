//! Step three and four of the scan (C2-I-004): the delimiter stack inside
//! each settled bracket construct and at top level (C2-I-007), then
//! attachment of attribute blocks (C2-I-009) and the caption mark (C2-B-207).

use super::scan::is_space;
use super::token::{Delim, K, Kind, Sort, Tok};
use crate::Arena;
use crate::ast::Node;
use crate::attr::AttrBlock;
use crate::chars::is_word;
use crate::tables;

/// What the delimiter pass reads besides the tokens.
pub struct Ctx<'a> {
    pub t: &'a str,
    pub comments: &'a [(usize, usize)],
    /// C2-I-118: the constructs the content may nest.
    pub cap: usize,
}

impl Ctx<'_> {
    /// The character before `i`, braced comments skipped (C2-I-026).
    #[must_use]
    pub fn before(&self, i: usize) -> Option<char> {
        char_before(self.t, self.comments, i)
    }

    /// The character at `i`, braced comments skipped; a backslash before a
    /// space reads as the no-break space (C2-I-011).
    #[must_use]
    pub fn after(&self, mut i: usize) -> Option<char> {
        loop {
            let k = self.comments.partition_point(|&(s, _)| s < i);
            match self.comments.get(k) {
                Some(&(s, e)) if s == i => i = e,
                _ => break,
            }
        }
        let mut cs = self.t.get(i..)?.chars();
        let c = cs.next()?;
        Some(if c == '\\' && cs.next() == Some(' ') {
            '\u{a0}'
        } else {
            c
        })
    }
}

/// The character before `i` in `t`, braced comments (sorted ranges) skipped.
#[must_use]
pub fn char_before(t: &str, comments: &[(usize, usize)], mut i: usize) -> Option<char> {
    loop {
        let k = comments.partition_point(|&(_, e)| e < i);
        match comments.get(k) {
            Some(&(s, e)) if e == i => i = s,
            _ => break,
        }
    }
    t.get(..i).and_then(|s| s.chars().next_back())
}

#[derive(Clone, Copy)]
pub struct Entry {
    tok: usize,
    mark: char,
    braced: bool,
}

/// Pairs delimiters, attaches attribute blocks and settles the caption mark.
/// `stacks` keeps the delimiter stacks of one bracket level each for the next content.
pub fn resolve<'a>(
    toks: &mut [Tok<'a>],
    ctx: &Ctx<'_>,
    arena: &'a Arena,
    stacks: &mut Vec<Vec<Entry>>,
    is_caption: bool,
) {
    group(toks, 0, toks.len(), 0, ctx, stacks);
    attach(toks, arena);
    if is_caption {
        caption(toks, ctx.t, arena);
    }
}

fn group(
    toks: &mut [Tok],
    lo: usize,
    hi: usize,
    base: usize,
    ctx: &Ctx<'_>,
    stacks: &mut Vec<Vec<Entry>>,
) {
    let mut stack = stacks.pop().unwrap_or_default();
    stack.clear();
    let mut k = lo;
    while k < hi {
        match toks.get(k).map(|t| &t.k) {
            Some(K::Open {
                sort: Sort::Bracket,
                close,
                ..
            }) => {
                let close = *close;
                group(toks, k + 1, close.min(hi), base + 1, ctx, stacks);
                k = close.max(k) + 1;
                continue;
            }
            Some(K::Delim(d)) => {
                let d = *d;
                delimiter(toks, &mut stack, k, d, base, ctx);
            }
            _ => {}
        }
        k += 1;
    }
    for e in stack.drain(..) {
        text(toks, e.tok);
    }
    stacks.push(stack);
}

fn text(toks: &mut [Tok], k: usize) {
    if let Some(t) = toks.get_mut(k) {
        t.make_text(true);
    }
}

fn node_name(mark: char, braced: bool) -> Option<&'static str> {
    let form = if braced { "braced" } else { "bare" };
    tables::DELIMITERS
        .iter()
        .find(|&&(m, _, f)| m == mark && f == form)
        .map(|&(_, n, _)| n)
}

fn delimiter(
    toks: &mut [Tok],
    stack: &mut Vec<Entry>,
    k: usize,
    d: Delim,
    base: usize,
    ctx: &Ctx<'_>,
) {
    let room = base + stack.len() < ctx.cap;
    match d {
        Delim::Bare { mark, may_open } => bare(toks, stack, k, mark, room && may_open, ctx),
        Delim::BracedOpen(c) if room => stack.push(Entry {
            tok: k,
            mark: c,
            braced: true,
        }),
        Delim::BracedOpen(_) => text(toks, k),
        Delim::BracedClose {
            mark,
            alone,
            may_open,
        } => {
            if let Some(j) = stack.iter().rposition(|e| e.braced && e.mark == mark) {
                let glued = stack.get(j).and_then(|e| toks.get(e.tok)).map(|t| t.v1)
                    == toks.get(k).map(|t| t.v0);
                if glued {
                    // C2-I-061: an opener glued to its own closer forms nothing.
                    let e = stack.remove(j);
                    text(toks, e.tok);
                    text(toks, k);
                } else {
                    close(toks, stack, j, k, Sort::Braced);
                }
            } else if alone && node_name(mark, false).is_some() {
                // C2-I-057: the mark is read by the bare rules and the brace is text.
                if let Some(t) = toks.get_mut(k) {
                    t.v1 = t.v0 + 1;
                    t.k = K::Delim(Delim::Bare { mark, may_open });
                }
                text(toks, k + 1);
                bare(toks, stack, k, mark, room && may_open, ctx);
            } else {
                text(toks, k);
            }
        }
    }
}

/// C2-I-047, C2-I-048, C2-I-051, C2-I-053.
fn bare(toks: &mut [Tok], stack: &mut Vec<Entry>, k: usize, c: char, room: bool, ctx: &Ctx<'_>) {
    let Some(&Tok { v0, v1, .. }) = toks.get(k) else {
        return;
    };
    let before = ctx.before(v0);
    let after = ctx.after(v1);
    let can_open = before.is_none_or(|b| !is_word(b)) && !is_space(after);
    let can_close = !is_space(before) && after.is_none_or(|a| !is_word(a));
    if can_close && let Some(j) = stack.iter().rposition(|e| !e.braced && e.mark == c) {
        let open = stack.get(j).map_or(k, |e| e.tok);
        if holds_own_mark(toks, open, k, c, ctx) {
            stack.remove(j);
            text(toks, open);
            text(toks, k);
        } else {
            close(toks, stack, j, k, Sort::Bare);
        }
        return;
    }
    if can_open && room {
        stack.push(Entry {
            tok: k,
            mark: c,
            braced: false,
        });
    } else {
        text(toks, k);
    }
}

/// C2-I-051, C2-I-059: the pair closes, every entry above it is text.
fn close(toks: &mut [Tok], stack: &mut Vec<Entry>, j: usize, k: usize, sort: Sort) {
    for e in stack.drain(j + 1..) {
        text(toks, e.tok);
    }
    let Some(e) = stack.pop() else { return };
    let Some(name) = node_name(e.mark, sort == Sort::Braced) else {
        text(toks, e.tok);
        text(toks, k);
        return;
    };
    if let Some(t) = toks.get_mut(e.tok) {
        t.k = K::Open {
            kind: Kind::Styled(name),
            sort,
            close: k,
        };
    }
    if let Some(t) = toks.get_mut(k) {
        t.k = K::Close {
            open: e.tok,
            attrs: None,
        };
    }
}

/// C2-I-053: the span's own content holds its mark between two word
/// characters; atoms, bracket constructs and braced spans do not count.
fn holds_own_mark(toks: &[Tok], open: usize, close: usize, c: char, ctx: &Ctx<'_>) -> bool {
    let mut m = open + 1;
    while m < close {
        let Some(t) = toks.get(m) else { break };
        match &t.k {
            K::Open {
                sort: Sort::Bracket | Sort::Braced,
                close: e,
                ..
            } => {
                m = (*e).max(m);
            }
            K::Text { val: None, .. } | K::Delim(_) if mark_between_words(ctx, t.v0, t.v1, c) => {
                return true;
            }
            _ => {}
        }
        m += 1;
    }
    false
}

fn mark_between_words(ctx: &Ctx<'_>, v0: usize, v1: usize, c: char) -> bool {
    let Some(s) = ctx.t.get(v0..v1) else {
        return false;
    };
    s.match_indices(c).any(|(p, _)| {
        let p = v0 + p;
        let before = ctx.before(p);
        let after = ctx.after(p + c.len_utf8());
        before.is_some_and(is_word) && after.is_some_and(is_word)
    })
}

fn is_host(toks: &[Tok], p: usize) -> bool {
    match toks.get(p).map(|t| &t.k) {
        Some(K::Close { .. }) => true,
        Some(K::Leaf { host, .. }) => *host,
        _ => false,
    }
}

/// C2-I-036, C2-I-039: glued blocks attach to the host they follow.
fn attach<'a>(toks: &mut [Tok<'a>], arena: &'a Arena) {
    let mut prev: Option<usize> = None;
    for k in 0..toks.len() {
        let Some(tok) = toks.get(k) else { break };
        match &tok.k {
            K::Skip => continue,
            K::Attr(_) => {
                let v0 = tok.v0;
                let v1 = tok.v1;
                let glued = prev.and_then(|p| toks.get(p)).is_some_and(|t| t.v1 == v0);
                if let Some(p) = prev.filter(|&p| glued && is_host(toks, p)) {
                    let Some(t) = toks.get_mut(k) else { break };
                    let mut block = match std::mem::replace(&mut t.k, K::Skip) {
                        K::Attr(b) => *b,
                        _ => AttrBlock::default(),
                    };
                    let end = append_glued(toks, k + 1, v1, &mut block);
                    if let Some(host) = toks.get_mut(p) {
                        add_attrs(host, block, arena);
                        host.v1 = end;
                    }
                    continue;
                }
                // C2-I-035: an unattached block is printed as written.
                if let Some(t) = toks.get_mut(k) {
                    t.k = K::DetachedAttr { mark: None };
                }
            }
            _ => {}
        }
        prev = Some(k);
    }
}

/// Appends the blocks from token `k` on that are glued to `end`, and returns the end of the run:
/// each write to a host copies all its attributes into the arena.
fn append_glued(toks: &mut [Tok<'_>], k: usize, mut end: usize, block: &mut AttrBlock) -> usize {
    let first_end = end;
    for t in toks.iter_mut().skip(k) {
        match &t.k {
            K::Skip => {}
            K::Attr(_) if t.v0 == end => {
                if let K::Attr(next) = std::mem::replace(&mut t.k, K::Skip) {
                    block.append(*next);
                }
                end = t.v1;
            }
            _ => break,
        }
    }
    if end != first_end {
        block.attrs.fold_keys();
    }
    end
}

fn add_attrs<'a>(host: &mut Tok<'a>, block: AttrBlock, arena: &'a Arena) {
    match &mut host.k {
        K::Close { attrs, .. } => match attrs {
            Some(a) => a.merge(block),
            None => *attrs = Some(Box::new(block)),
        },
        K::Leaf { node, .. } => {
            let ordinary = !matches!(node, crate::ast::Node::Span(_));
            if let Some(slot) = node.attrs_slot() {
                let mut a = slot
                    .take()
                    .map(super::super::ast::Attrs::owned)
                    .unwrap_or_default();
                a.merge(block.attrs);
                if ordinary {
                    crate::ast::owned::dedupe_keys(&mut a.key_values);
                } else {
                    crate::ast::owned::dedupe_keys_semantic(&mut a.key_values);
                }
                *slot = (!a.is_empty()).then(|| arena.attrs(&a));
            }
            if let Some(lang) = block.lang {
                super::build::set_lang(node, Some(arena.str(&lang)));
            }
        }
        _ => {}
    }
}

/// C2-B-207: the first bare `#` outside inline markup is the caption mark.
fn caption<'a>(toks: &mut [Tok<'a>], source: &str, arena: &'a Arena) {
    let mut depth = 0usize;
    let mut done = false;
    for t in toks.iter_mut() {
        match t.k {
            K::Open { .. } => depth += 1,
            K::Close { .. } => depth = depth.saturating_sub(1),
            K::CaptionMark if depth == 0 && !done => {
                done = true;
                t.k = K::Leaf {
                    node: Node::CaptionNumber(arena.alloc(crate::ast::CaptionNumber::default())),
                    host: false,
                    transparent: false,
                };
            }
            K::DetachedAttr { ref mut mark } if depth == 0 && !done => {
                if let Some(i) = detached_mark(source.as_bytes(), t.v0, t.v1) {
                    *mark = Some(i);
                    done = true;
                }
            }
            K::CaptionMark => t.make_text(true),
            _ => {}
        }
    }
}

/// The first unescaped caption mark in a detached attribute's literal source.
fn detached_mark(bytes: &[u8], from: usize, to: usize) -> Option<usize> {
    let mut escaped = false;
    for i in from..to {
        match bytes.get(i) {
            Some(b'\\') => escaped = !escaped,
            Some(b'#')
                if !escaped
                    && bytes.get(i + 1).is_none_or(|c| {
                        !c.is_ascii_alphanumeric() && !matches!(c, b'_' | b'-')
                    }) =>
            {
                return Some(i);
            }
            _ => escaped = false,
        }
    }
    None
}
