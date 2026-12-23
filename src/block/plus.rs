//! Attaching a block with `+` (C2-B-240 to C2-B-253, C2-B-256).
//!
//! A region line is read as if the host's continuation prefix stood in front
//! of it: the walk starts with every container up to the host matched and the
//! cursor at the prefix column, so no virtual line is built.

use super::events::{ContainerKind, Event};
use super::line::Cursor;
use super::shapes;
use super::{Kind, Leaf, LineCommentFence, Parser, Walk};
use crate::source::Source;
use crate::tables::LIST_END_BLANK_LINES;

/// A plus form the block pass met: the `+` and, for an effective one, the
/// replacement of its fix range by the plus-free form (C2-B-252, C2-W-162).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlusForm {
    /// Offset of the `+`.
    pub plus: usize,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The fix range and its plus-free text.
    Attached {
        start: usize,
        end: usize,
        text: String,
    },
    /// The message of `plus-refused` that names the reason (C2-W-163).
    Refused(Refusal),
}

/// Why a plus is text, in the order of the `plus-refused` messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    BlankAbove,
    NextBlank,
    NextIndented,
    CommentAfterMarker,
    Other,
}

impl Refusal {
    #[must_use]
    pub const fn message(self) -> usize {
        self as usize
    }
}

/// An attachment region (C2-B-246).
#[derive(Debug, Clone, Copy)]
pub(super) struct Region {
    /// Stack index of the host list item or quote.
    host: usize,
    /// Whether the first block of the region has opened.
    target: bool,
    /// The record of the plus in `plus_forms`, and the lines of its fix range.
    form: usize,
    first_line: usize,
    last_line: usize,
    /// The closing run of the body the plus ended (C2-B-256).
    closer: Option<Run>,
}

/// A fence run: its character and length.
#[derive(Debug, Clone, Copy)]
struct Run {
    ch: char,
    len: usize,
}

/// A marker-line plus that took effect: the next line continues the marker line (C2-B-252).
#[derive(Debug, Clone, Copy)]
pub(super) struct MarkerMerge {
    host: usize,
    col: usize,
    qbase: usize,
    form: usize,
    plus: usize,
}

impl<'a> Parser<'a> {
    /// Runs the plus rules for a line before the ordinary pipeline; true when
    /// they consumed it. A region line goes on with the host prefix (`line_walk`).
    pub(super) fn plus_step(&mut self, cur: Cursor<'a>, s: usize, e: usize) -> bool {
        if let Some(m) = self.marker_merge.take() {
            self.merge_marker_line(m, cur, e);
            return true;
        }
        if let Some(r) = self.region {
            if self.region_member(r, cur) {
                let target =
                    r.target || !Self::before_target(&self.virtual_walk(cur, r.host, false));
                self.region = Some(Region {
                    target,
                    last_line: self.line_no,
                    ..r
                });
                return false;
            }
            self.end_region();
        }
        self.standalone_plus(cur, s, e)
    }

    /// The walk of a line: with the host prefix inside a region (C2-B-251).
    pub(super) fn line_walk(&self, cur: Cursor<'a>, blank: bool) -> Walk<'a> {
        match self.region {
            Some(r) => self.virtual_walk(cur, r.host, blank),
            None => self.walk(cur, blank),
        }
    }

    pub(super) const fn in_region(&self) -> bool {
        self.region.is_some()
    }

    /// The column behind the host prefix and the column behind its last quote mark.
    fn prefix_cols(&self, host: usize) -> (usize, usize) {
        let (mut col, mut qbase) = (0, 0);
        for c in self.stack.iter().take(host + 1).skip(1) {
            match c.kind {
                Kind::Quote => {
                    col += 2;
                    qbase = col;
                }
                _ => {
                    if let Some((_, content)) = c.kind.indent_cols() {
                        col = qbase + content;
                    }
                }
            }
        }
        (col, qbase)
    }

    fn virtual_walk(&self, cur: Cursor<'a>, host: usize, blank: bool) -> Walk<'a> {
        let (col, qbase) = self.prefix_cols(host);
        let mut c = cur;
        c.col = col;
        let mut w = Walk {
            matched: host + 1,
            cur: c,
            body: c,
            qbase,
            missing_quote: None,
        };
        self.walk_from(&mut w, host + 1, blank);
        w
    }

    /// Leading attribute and comment-only lines wait for the target (C2-B-246).
    fn before_target(w: &Walk<'_>) -> bool {
        let k = w.cur.after_blanks();
        shapes::comment_only(k.rest()) || shapes::attribute_line(&k).is_some()
    }

    /// C2-B-240, C2-B-242 to C2-B-245.
    fn standalone_plus(&mut self, cur: Cursor<'a>, s: usize, e: usize) -> bool {
        if !is_plus(cur.text) || self.line_no == 0 {
            return false;
        }
        let host = self.stack.len() - 1;
        // C2-B-242: an open stanza takes the plus as a lazy line (C2-B-024); a fence, comment or
        // line block body takes no other line its containers do not own, so the plus is tested.
        if matches!(
            self.leaf.as_ref().map(|l| &l.leaf),
            Some(Leaf::LineBlock {
                stanza_open: true,
                ..
            })
        ) {
            return false;
        }
        let (ps, pe) = self.src.line_range(self.line_no - 1);
        let above = self.src.slice(ps, pe);
        if !self.hosts(host) {
            if self
                .stack
                .iter()
                .any(|c| matches!(c.kind, Kind::Item { .. } | Kind::Quote))
            {
                self.refuse(s, Refusal::Other);
            }
            return false;
        }
        if above.bytes().all(|b| matches!(b, b' ' | b'\t' | b'>')) {
            self.refuse(s, Refusal::BlankAbove);
            return false;
        }
        let next = self.next_seen_line(self.line_no + 1);
        if let Some(why) = next.map_or(Some(Refusal::Other), refusal) {
            self.refuse(s, why);
            return false;
        }
        // C2-B-245: the plus line reads as the host's blank line.
        self.line_end = e;
        self.prev_blank = true;
        self.def_tail = None;
        let closer = self.ended_body(host);
        if closer.is_some() {
            self.close_body_at_plus();
        }
        let walk = self.virtual_walk(Cursor::new("", s), host, true);
        self.blank_line(&walk, s, s);
        self.region = Some(Region {
            host,
            target: false,
            form: self.attached(s),
            first_line: self.line_no,
            last_line: self.line_no,
            closer,
        });
        true
    }

    /// C2-B-256: the closing run of the open fence or comment block that stands left of the
    /// content column of its item, which the plus ends. A comment block may stand in a line block
    /// (C2-B-123).
    fn ended_body(&self, host: usize) -> Option<Run> {
        let Kind::Item { content_col, .. } = self.stack.get(host)?.kind else {
            return None;
        };
        let (ch, len, indent) = match self.leaf.as_ref()?.leaf {
            Leaf::Code { len, indent, .. } => ('`', len, indent),
            Leaf::CommentBlock { len, indent, .. } => ('%', len, indent),
            Leaf::LineBlock {
                comment: Some(LineCommentFence { len, indent, .. }),
                ..
            } => ('%', len, indent),
            _ => return None,
        };
        (indent < content_col).then_some(Run { ch, len })
    }

    /// C2-B-252: a blank line of a region holds nothing behind the host prefix.
    pub(super) fn blank_region_line(&self, s: usize, e: usize) -> bool {
        self.in_region() && crate::chars::is_blank_line(self.src.slice(s, e))
    }

    fn refuse(&mut self, plus: usize, why: Refusal) {
        self.plus_forms.push(PlusForm {
            plus,
            outcome: Outcome::Refused(why),
        });
    }

    /// Records an effective plus; its fix is filled in when the region ends.
    fn attached(&mut self, plus: usize) -> usize {
        self.plus_forms.push(PlusForm {
            plus,
            outcome: Outcome::Attached {
                start: 0,
                end: 0,
                text: String::new(),
            },
        });
        self.plus_forms.len() - 1
    }

    /// Ends the open region and writes the plus-free form of its fix range (C2-B-252).
    pub(super) fn end_region(&mut self) {
        let Some(r) = self.region.take() else { return };
        let pluses = std::mem::take(&mut self.region_pluses);
        let prefix = self.prefix_text(r.host);
        let Some(form) = self.plus_forms.get_mut(r.form) else {
            return;
        };
        let after = physical_line(self.src, r.last_line + 1);
        form.outcome = plus_free(
            self.src,
            &prefix,
            (r.first_line, r.last_line),
            form.plus,
            &pluses,
            after,
        );
        if let (Some(run), Outcome::Attached { text, .. }) = (r.closer, &mut form.outcome) {
            let (_, e) = self.src.line_range(r.first_line);
            let terminator = self.src.slice(e, self.src.line_end_with_break(r.first_line));
            let fence: String = std::iter::repeat_n(run.ch, run.len).collect();
            text.insert_str(0, &format!("{prefix}{fence}{terminator}"));
        }
    }

    /// The host's continuation prefix (C2-B-251).
    fn prefix_text(&self, host: usize) -> String {
        let mut out = String::new();
        let mut col = 0;
        for c in self.stack.iter().take(host + 1).skip(1) {
            if matches!(c.kind, Kind::Quote) {
                out.push_str("> ");
                col = 0;
            } else if let Some((_, content)) = c.kind.indent_cols() {
                out.extend(std::iter::repeat_n(' ', content.saturating_sub(col)));
                col = content.max(col);
            }
        }
        out
    }

    /// C2-B-241, C2-B-244: called with the cursor behind a just opened item marker.
    pub(super) fn marker_plus(&mut self, k: &Cursor<'_>, line_start: usize) -> bool {
        if !is_plus(k.after_blanks().rest()) {
            return false;
        }
        let host = self.stack.len() - 1;
        let Some(item) = self.stack.get(host) else {
            return false;
        };
        if !matches!(item.kind, Kind::Item { .. }) || item.start < line_start {
            return false;
        }
        let plus = k.after_blanks();
        if self.region.is_some() {
            self.region_pluses.push(plus.offset());
            return false;
        }
        if let Some(why) = self.marker_refusal(host) {
            self.refuse(plus.offset(), why);
            return false;
        }
        let qbase = self.prefix_cols(host).1;
        let form = self.attached(plus.offset());
        self.marker_merge = Some(MarkerMerge {
            host,
            col: plus.col,
            qbase,
            form,
            plus: plus.offset(),
        });
        true
    }

    /// C2-B-244: why the line after a marker-line plus refuses it, if it does.
    fn marker_refusal(&self, host: usize) -> Option<Refusal> {
        let Some(next) = self.physical_line(self.line_no + 1) else {
            return Some(Refusal::Other);
        };
        if let Some(why) = refusal(next) {
            return Some(why);
        }
        // The next line is read through the prefixes it carries, as it would be on its own.
        let cur = Cursor::new(next, self.src.line_range(self.line_no + 1).0);
        let k = self.walk(cur, false).cur.after_blanks();
        if shapes::comment_only(k.rest()) {
            return Some(Refusal::CommentAfterMarker);
        }
        (self.host_sibling(host, cur) || shapes::attribute_line(&k).is_some())
            .then_some(Refusal::Other)
    }

    /// The target's first line continues the marker line (C2-B-252).
    fn merge_marker_line(&mut self, m: MarkerMerge, cur: Cursor<'a>, e: usize) {
        self.line_end = e;
        self.prev_blank = false;
        self.def_tail = None;
        for c in self.stack.iter_mut().take(m.host + 1) {
            if matches!(c.kind, Kind::Quote) {
                c.end = c.end.max(e);
            }
        }
        let mut c = cur;
        c.col = m.col;
        // C2-B-046, C2-B-245: a box that starts the target's first line stands behind the marker.
        let marker = self.stack.get(m.host).map_or(m.plus, |item| item.start);
        if let Some(state) = shapes::merged_task(self.src.slice(marker, m.plus), cur.text)
            && let Some(Event::Enter {
                kind: ContainerKind::Item { task },
                ..
            }) = self.events.last_mut()
        {
            *task = Some(state);
            c.bump_n(shapes::TASK_BOX);
        }
        self.region = Some(Region {
            host: m.host,
            target: true,
            form: m.form,
            first_line: self.line_no - 1,
            last_line: self.line_no,
            closer: None,
        });
        self.blank_run = 0;
        self.open_line_after_marker(c, m.qbase, e);
    }

    fn hosts(&self, host: usize) -> bool {
        host > 0
            && self
                .stack
                .get(host)
                .is_some_and(|c| matches!(c.kind, Kind::Item { .. } | Kind::Quote))
    }

    fn opaque_open(&self) -> bool {
        matches!(
            self.leaf.as_ref().map(|l| &l.leaf),
            Some(Leaf::Code { .. } | Leaf::CommentBlock { .. } | Leaf::LineBlock { .. })
        )
    }

    fn physical_line(&self, i: usize) -> Option<&'a str> {
        physical_line(self.src, i)
    }

    /// The next line block structure sees: comment-only lines do not count (C2-B-243).
    fn next_seen_line(&self, from: usize) -> Option<&'a str> {
        let mut i = from;
        loop {
            let line = self.physical_line(i)?;
            let r = line.trim_start_matches([' ', '\t']);
            if !shapes::comment_only(r) || crate::include::is_carve_region_marker(r) {
                return Some(line);
            }
            i += 1;
        }
    }

    /// C2-B-246 to C2-B-250: whether a line stays in the region.
    fn region_member(&self, r: Region, cur: Cursor<'a>) -> bool {
        let h = r.host;
        if !r.target {
            if cur.is_blank() {
                // C2-B-248: a body the plus left open keeps its blank lines in the region.
                return self.region_body_open(h, &self.virtual_walk(cur, h, true));
            }
            let k = cur.after_blanks();
            // C2-B-247: a region marker is tested on its authored line first.
            if crate::include::is_carve_region_marker(k.rest()) {
                return self.walk(cur, false).matched > h;
            }
            return true;
        }
        let blank = cur.is_blank();
        let w = self.virtual_walk(cur, h, blank);
        if self.region_body_open(h, &w) {
            return true;
        }
        if blank || self.host_sibling(h, cur) {
            return false;
        }
        self.caption_member(h, &w) || self.target_member(h, &w)
    }

    /// C2-B-248: an open fence, div or comment body of the region.
    fn region_body_open(&self, h: usize, w: &Walk<'_>) -> bool {
        let fence = self.opaque_open()
            && self
                .leaf
                .as_ref()
                .is_some_and(|l| l.depth > h && l.depth <= w.matched)
            || self.closes_comment(&w.cur.after_blanks());
        fence
            || self
                .stack
                .iter()
                .take(w.matched)
                .skip(h + 1)
                .any(|c| matches!(c.kind, Kind::Div { .. }))
    }

    /// C2-B-109: a bare run closes the open comment block on any line, also one
    /// that its containers do not own.
    pub(super) fn closes_comment(&self, k: &Cursor<'_>) -> bool {
        let len = match self.leaf.as_ref().map(|l| &l.leaf) {
            Some(Leaf::CommentBlock { len, .. }) => *len,
            Some(Leaf::LineBlock {
                comment: Some(fence),
                ..
            }) => fence.len,
            _ => return false,
        };
        shapes::bare_run(k, b'%') >= len
    }

    /// C2-B-248: a marker that continues the host item's list without the prefix.
    fn host_sibling(&self, h: usize, cur: Cursor<'a>) -> bool {
        let Some(Kind::List { kind, .. }) = self.stack.get(h - 1).map(|c| &c.kind) else {
            return false;
        };
        let w = self.walk(cur, false);
        w.matched == h
            && shapes::list_marker(&w.cur.after_blanks())
                .is_some_and(|m| shapes::marker_matches(*kind, m.kind))
    }

    /// C2-B-249: the caption of the target, its continuation, and comment lines
    /// while the target is open or can still take a caption.
    fn caption_member(&self, h: usize, w: &Walk<'_>) -> bool {
        let k = w.cur.after_blanks();
        let captionable = self.closed.is_some_and(|c| c.target && c.depth == h + 1);
        let caption = self
            .leaf
            .as_ref()
            .filter(|l| l.depth > h && matches!(l.leaf, Leaf::Caption { .. }));
        if caption.is_some() && self.leaf_takes(w) {
            return true;
        }
        // Behind the caption of a block inside it the target can still take its own caption.
        let captioned = caption.is_some_and(|l| l.depth == h + 1);
        if !captioned && shapes::caption(&k).is_some() {
            return captionable || self.open_target_takes_caption(h, w);
        }
        let open = self.leaf.is_some() || self.stack.len() > h + 1;
        (open || captionable)
            && shapes::comment_only(k.rest())
            && !crate::include::is_carve_region_marker(k.rest())
            && !self.comment_closes_target(h, w)
    }

    /// C2-B-249: whether the open target is a quote, or its open leaf is a table or an interrupted paragraph.
    fn open_target_takes_caption(&self, h: usize, w: &Walk<'_>) -> bool {
        let quote = self
            .stack
            .get(h + 1)
            .is_some_and(|c| matches!(c.kind, Kind::Quote));
        let open = self.leaf.as_ref().filter(|l| l.depth > h).map(|l| &l.leaf);
        quote
            || matches!(open, Some(Leaf::Table { .. }))
            || matches!(open, Some(Leaf::Para { .. })) && self.interrupts(w)
    }

    /// C2-B-250: a comment line that ends an opaque body closes the target with
    /// it, except a quote, which may still take a caption (C2-B-249).
    fn comment_closes_target(&self, h: usize, w: &Walk<'_>) -> bool {
        self.opaque_open()
            && !self.stanza_takes(w)
            && self
                .comment_keeps(w)
                .is_some_and(|(keep, quote)| keep <= h + 1 && !quote)
    }

    /// C2-B-249: a line whose prefixed reading places it in the target.
    fn target_member(&self, h: usize, w: &Walk<'_>) -> bool {
        let t = h + 1;
        let lazy = self.leaf.as_ref().is_some_and(|l| l.depth > h) && self.leaf_takes(w);
        let Some(target) = self.stack.get(t) else {
            return lazy;
        };
        // C2-B-052: also blank lines that an open body holds back end the target list.
        let continues = self.blank_run < LIST_END_BLANK_LINES;
        lazy || match target.kind {
            Kind::List { kind, .. } => {
                w.matched > t + 1
                    || w.matched == t + 1
                        && continues
                        && shapes::list_marker(&w.cur.after_blanks())
                            .is_some_and(|m| shapes::marker_matches(kind, m.kind))
            }
            Kind::DescList { .. } => {
                let k = w.cur.after_blanks();
                w.matched > t + 1
                    || w.matched == t + 1
                        && continues
                        && self
                            .desc_entry_at(w.matched, &k, k.col - w.qbase)
                            .is_some()
            }
            _ => w.matched > t,
        }
    }

    /// Whether the open leaf takes the line as a continuation (C2-B-012, C2-B-024, C2-B-170).
    fn leaf_takes(&self, w: &Walk<'_>) -> bool {
        let Some(open) = &self.leaf else { return false };
        let k = w.cur.after_blanks();
        match &open.leaf {
            Leaf::Para { .. } => !self.interrupts(w),
            Leaf::Heading { marker_col, .. }
            | Leaf::Term { marker_col, .. }
            | Leaf::Caption { marker_col, .. } => {
                w.matched == self.stack.len()
                    && w.missing_quote.is_none()
                    && k.col - w.qbase > *marker_col
                    && !self.interrupts(w)
            }
            Leaf::Table { .. } => {
                w.matched == self.stack.len()
                    && (shapes::table_row_shape(&k).is_some()
                        || super::open::table_continuation(&k))
            }
            Leaf::LineBlock { .. } => self.stanza_takes(w),
            _ => false,
        }
    }
}

/// Whether some line ends in a `+` and blanks, the only lines a plus form can stand on.
fn may_hold_plus(source: &str) -> bool {
    let b = source.as_bytes();
    b.iter().enumerate().any(|(i, &c)| {
        c == b'+'
            && b.get(i + 1..)
                .unwrap_or(&[])
                .iter()
                .find(|&&n| n != b' ' && n != b'\t')
                .is_none_or(|&n| n == b'\n' || n == b'\r')
    })
}

/// The plus forms of a source, without a block pass when no line can hold one.
#[must_use]
pub fn forms(src: &Source<'_>) -> Vec<PlusForm> {
    if !may_hold_plus(src.text()) {
        return Vec::new();
    }
    super::scan(src).plus
}

/// The fix range of each effective plus and whether it is a marker-line plus.
#[must_use]
pub fn attached(source: &str) -> Vec<(usize, usize, bool)> {
    let src = Source::new(source);
    forms(&src)
        .into_iter()
        .filter_map(|f| match f.outcome {
            Outcome::Attached { start, end, .. } => Some((
                src.original_offset(start),
                src.original_offset(end),
                f.plus > start,
            )),
            Outcome::Refused(_) => None,
        })
        .collect()
}

/// `+` at column 0 followed only by spaces and tabs (C2-B-240, C2-B-241).
fn is_plus(line: &str) -> bool {
    line.strip_prefix('+')
        .is_some_and(|r| r.bytes().all(|b| matches!(b, b' ' | b'\t')))
}

/// C2-B-244: why a next line refuses a plus: blank, indented or a region marker.
fn refusal(line: &str) -> Option<Refusal> {
    if crate::chars::is_blank_line(line) {
        Some(Refusal::NextBlank)
    } else if matches!(line.as_bytes().first(), Some(b' ' | b'\t')) {
        Some(Refusal::NextIndented)
    } else if crate::include::is_carve_region_marker(line) {
        Some(Refusal::Other)
    } else {
        None
    }
}

/// Line `i` as authored, unless it is the empty line behind a final line feed.
fn physical_line<'s>(src: &'s Source<'s>, i: usize) -> Option<&'s str> {
    let n = src.line_count();
    if i >= n {
        return None;
    }
    let (s, e) = src.line_range(i);
    if i + 1 == n && s == e {
        return None;
    }
    Some(src.slice(s, e))
}

/// The plus-free form of lines `first..=last` (C2-B-252, C2-B-253). `after` is
/// the line behind the region, which decides whether a produced `+` is escaped;
/// `pluses` are the marker-line `+` the parser read in the region, in order.
fn plus_free(
    src: &Source<'_>,
    prefix: &str,
    (first, last): (usize, usize),
    plus: usize,
    pluses: &[usize],
    after: Option<&str>,
) -> Outcome {
    let bare = prefix.trim_end_matches([' ', '\t']);
    let (start, first_end) = src.line_range(first);
    let marker = plus > start;
    // Each line of the plus-free form with the terminator it keeps.
    // The last part tells whether a `+` can stand directly behind an item marker in it:
    // on the merged line, and where the parser read one.
    let mut lines: Vec<(String, &str, bool)> = Vec::new();
    for i in first..=last {
        let (s, e) = src.line_range(i);
        let line = src.slice(s, e);
        let terminator = src.slice(e, src.line_end_with_break(i));
        if marker && i == first {
            continue;
        }
        let merged = marker && i == first + 1;
        let text = if merged {
            format!("{}{line}", src.slice(start, plus))
        } else if i == first || crate::chars::is_blank_line(line) {
            bare.to_string()
        } else {
            format!("{prefix}{line}")
        };
        let from = pluses.partition_point(|&at| at < s);
        let produced = merged || pluses.get(from).is_some_and(|&at| at < e);
        lines.push((text, terminator, produced));
    }
    let escapes: Vec<Option<usize>> = (0..lines.len())
        .map(|j| {
            let (text, _, produced) = lines.get(j)?;
            let next = lines.get(j + 1).map(|(text, ..)| text.as_str()).or(after);
            produced.then(|| produced_plus(text, next)).flatten()
        })
        .collect();
    let mut text = String::new();
    for ((line, terminator, _), escape) in lines.iter_mut().zip(escapes) {
        if let Some(at) = escape {
            line.insert(at, '\\');
        }
        text.push_str(line);
        text.push_str(terminator);
    }
    // C2-W-162: the range ends after the last region line, its line break included.
    let end = src.line_end_with_break(last).max(first_end);
    Outcome::Attached { start, end, text }
}

/// C2-B-253: where a line of the plus-free form holds a marker-line `+` that
/// would attach the line after it; that `+` is written `\+`.
fn produced_plus(line: &str, next: Option<&str>) -> Option<usize> {
    let content = behind_markers(line);
    let marker = content.marker?;
    if !is_plus(line.get(content.at..)?) {
        return None;
    }
    let next = next?;
    if refusal(next).is_some() {
        return None;
    }
    let after = behind_markers(next);
    let rest = next.get(after.quoted..).unwrap_or("");
    let sibling = after.first.is_some_and(|first| {
        after.quotes == content.quotes
            && first.col == marker.col
            && shapes::marker_matches(marker.kind, first.kind)
    });
    let attaches = !shapes::comment_only(rest)
        && shapes::attribute_line(&Cursor::new(rest, 0)).is_none()
        && !sibling;
    attaches.then_some(content.at)
}

/// A list marker of a line: its kind and column.
#[derive(Clone, Copy)]
struct Marker {
    kind: shapes::MarkerKind,
    col: usize,
}

/// The prefixes of a line: its quote marks, the first marker behind them, the
/// marker its content stands directly behind, and where that content starts.
struct Prefixes {
    quotes: usize,
    quoted: usize,
    first: Option<Marker>,
    marker: Option<Marker>,
    at: usize,
}

fn behind_markers(line: &str) -> Prefixes {
    let mut c = Cursor::new(line, 0);
    let mut out = Prefixes {
        quotes: 0,
        quoted: 0,
        first: None,
        marker: None,
        at: 0,
    };
    loop {
        c.skip_blanks();
        if let Some(next) = shapes::quote_mark(&c) {
            c = next;
            out.marker = None;
            if out.first.is_none() {
                out.quotes += 1;
                out.quoted = c.pos;
            }
        } else if let Some(m) = shapes::list_marker(&c) {
            let found = Marker {
                kind: m.kind,
                col: c.col,
            };
            out.first.get_or_insert(found);
            out.marker = Some(found);
            c.pos = m.content;
            c.col = m.content_col;
        } else {
            out.at = c.pos;
            return out;
        }
    }
}
