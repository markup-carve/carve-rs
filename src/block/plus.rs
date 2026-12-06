//! Attaching a block with `+` (C2-B-240 to C2-B-253).
//!
//! A region line is read as if the host's continuation prefix stood in front
//! of it: the walk starts with every container up to the host matched and the
//! cursor at the prefix column, so no virtual line is built.

use super::line::Cursor;
use super::shapes;
use super::{Kind, Leaf, Parser, Walk};

/// An attachment region (C2-B-246).
#[derive(Debug, Clone, Copy)]
pub(super) struct Region {
    /// Stack index of the host list item or quote.
    host: usize,
    /// Whether the first block of the region has opened.
    target: bool,
}

/// A marker-line plus that took effect: the next line continues the marker line (C2-B-252).
#[derive(Debug, Clone, Copy)]
pub(super) struct MarkerMerge {
    host: usize,
    col: usize,
    qbase: usize,
}

/// What the plus rules made of a line.
pub(super) enum Step {
    /// The line is consumed.
    Done,
    /// The line is read with the host prefix.
    Region,
    /// The line is read as authored.
    Authored,
}

impl<'a> Parser<'a> {
    /// Runs the plus rules for a line before the ordinary pipeline.
    pub(super) fn plus_step(&mut self, cur: Cursor<'a>, s: usize, e: usize) -> Step {
        if let Some(m) = self.marker_merge.take() {
            self.merge_marker_line(m, cur, e);
            return Step::Done;
        }
        if let Some(r) = self.region {
            if self.region_member(r, cur) {
                if !r.target && !Self::before_target(&self.virtual_walk(cur, r.host, false)) {
                    self.region = Some(Region { target: true, ..r });
                }
                return Step::Region;
            }
            self.region = None;
        }
        if self.standalone_plus(cur, s, e) {
            return Step::Done;
        }
        Step::Authored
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
        if !self.hosts(host) || self.opaque_open() {
            return false;
        }
        let (ps, pe) = self.src.line_range(self.line_no - 1);
        if self
            .src
            .slice(ps, pe)
            .bytes()
            .all(|b| matches!(b, b' ' | b'\t' | b'>'))
        {
            return false;
        }
        let Some(next) = self.next_seen_line(self.line_no + 1) else {
            return false;
        };
        if !starts_block_at_column_0(next) {
            return false;
        }
        // C2-B-245: the plus line reads as the host's blank line.
        self.line_end = e;
        self.prev_blank = true;
        self.def_tail = None;
        let walk = self.virtual_walk(Cursor::new("", s), host, true);
        self.blank_line(&walk, s, s);
        self.region = Some(Region {
            host,
            target: false,
        });
        true
    }

    /// C2-B-241, C2-B-244: called with the cursor behind a just opened item marker.
    pub(super) fn marker_plus(&mut self, k: &Cursor<'_>, line_start: usize) -> bool {
        if self.region.is_some() || !is_plus(k.after_blanks().rest()) {
            return false;
        }
        let host = self.stack.len() - 1;
        let Some(item) = self.stack.get(host) else {
            return false;
        };
        if !matches!(item.kind, Kind::Item { .. }) || item.start < line_start {
            return false;
        }
        let Some(next) = self.physical_line(self.line_no + 1) else {
            return false;
        };
        if !starts_block_at_column_0(next) || shapes::comment_only(next) {
            return false;
        }
        let c = Cursor::new(next, 0);
        if shapes::attribute_line(&c).is_some() {
            return false;
        }
        let sibling = match self.stack.get(host - 1).map(|l| &l.kind) {
            Some(Kind::List { kind, .. }) => {
                shapes::list_marker(&c).is_some_and(|m| shapes::marker_matches(*kind, m.kind))
            }
            _ => false,
        };
        if sibling {
            return false;
        }
        let qbase = self.prefix_cols(host).1;
        self.marker_merge = Some(MarkerMerge {
            host,
            col: k.after_blanks().col,
            qbase,
        });
        true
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
        self.region = Some(Region {
            host: m.host,
            target: true,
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

    /// Line `i` as authored, unless it is the empty line behind a final line feed.
    fn physical_line(&self, i: usize) -> Option<&'a str> {
        let n = self.src.line_count();
        if i >= n {
            return None;
        }
        let (s, e) = self.src.line_range(i);
        if i + 1 == n && s == e {
            return None;
        }
        Some(self.src.slice(s, e))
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
                return false;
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
                .is_some_and(|l| l.depth > h && l.depth <= w.matched);
        fence
            || self
                .stack
                .iter()
                .skip(h + 1)
                .any(|c| matches!(c.kind, Kind::Div { .. }))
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
    /// while the target can still take a caption.
    fn caption_member(&self, h: usize, w: &Walk<'_>) -> bool {
        let k = w.cur.after_blanks();
        let captionable = self.closed.is_some_and(|c| c.target && c.depth == h + 1);
        if matches!(self.leaf.as_ref().map(|l| &l.leaf), Some(Leaf::Caption { .. }))
            && self.leaf.as_ref().is_some_and(|l| l.depth > h)
        {
            return self.leaf_takes(w);
        }
        if shapes::caption(&k).is_some() {
            let open = self.leaf.as_ref().filter(|l| l.depth > h).map(|l| &l.leaf);
            let quote = self
                .stack
                .get(h + 1)
                .is_some_and(|c| matches!(c.kind, Kind::Quote));
            return captionable
                || quote
                || matches!(open, Some(Leaf::Table { .. }))
                || matches!(open, Some(Leaf::Para { .. })) && self.interrupts(w);
        }
        self.leaf.is_none() && captionable && shapes::comment_only(k.rest())
    }

    /// C2-B-249: a line whose prefixed reading places it in the target.
    fn target_member(&self, h: usize, w: &Walk<'_>) -> bool {
        let t = h + 1;
        let lazy = self.leaf.as_ref().is_some_and(|l| l.depth > h) && self.leaf_takes(w);
        let Some(target) = self.stack.get(t) else {
            return lazy;
        };
        lazy || match target.kind {
            Kind::Quote => w.matched > t,
            Kind::List { kind, .. } => {
                w.matched > t + 1
                    || w.matched == t + 1
                        && shapes::list_marker(&w.cur.after_blanks())
                            .is_some_and(|m| shapes::marker_matches(kind, m.kind))
            }
            Kind::DescList { col, .. } => {
                let k = w.cur.after_blanks();
                w.matched > t + 1
                    || w.matched == t + 1
                        && k.col - w.qbase == col
                        && shapes::desc_mark(&k).is_some()
            }
            _ => w.matched > t,
        }
    }

    /// Whether the open leaf takes the line as a continuation (C2-B-012, C2-B-170).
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
            _ => false,
        }
    }
}

/// `+` at column 0 followed only by spaces and tabs (C2-B-240, C2-B-241).
fn is_plus(line: &str) -> bool {
    line.strip_prefix('+')
        .is_some_and(|r| r.bytes().all(|b| matches!(b, b' ' | b'\t')))
}

/// C2-B-244: nonblank, no region marker, and at document column 0.
fn starts_block_at_column_0(line: &str) -> bool {
    !crate::chars::is_blank_line(line)
        && !matches!(line.as_bytes().first(), Some(b' ' | b'\t'))
        && !crate::include::is_carve_region_marker(line)
}
