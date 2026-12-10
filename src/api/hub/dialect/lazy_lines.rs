//! carve-rs#5598: micromark reads an attribute line as a flow construct, so the line after it is never a lazy
//! continuation of a container. comrak reads both lines as one paragraph; this finds the containers that line leaves.
use comrak::nodes::{ListType, Node, NodeHeading, NodeValue};

/// When the line after `soft` is lazy, moves the rest of `paragraph` behind the containers that line leaves and
/// returns that new paragraph.
pub(super) fn split_after<'a>(
    arena: &'a comrak::Arena<'a>,
    paragraph: Node<'a>,
    soft: Node<'a>,
    read: &str,
    starts: &[usize],
) -> Option<Node<'a>> {
    let first = paragraph.data.borrow().sourcepos.start.line;
    let line_at = |index: usize| read.get(*starts.get(index)?..)?.split('\n').next();
    let line = line_at(first)?;
    let top = left_containers(paragraph, line)?;
    let opener_len = line_at(first - 1)?.len();
    let moved = arena.alloc(NodeValue::Paragraph.into());
    for node in soft.following_siblings().skip(1).collect::<Vec<_>>() {
        node.detach();
        moved.append(node);
    }
    soft.detach();
    let mut pos = paragraph.data.borrow().sourcepos;
    moved.data.borrow_mut().sourcepos = comrak::nodes::Sourcepos {
        start: (first + 1, 1 + line.len() - line.trim_start().len()).into(),
        end: pos.end,
    };
    pos.end = (first, opener_len).into();
    paragraph.data.borrow_mut().sourcepos = pos;
    top.insert_after(moved);
    split_list(arena, top, paragraph);
    Continued::new(arena, moved, (read, starts)).lists();
    Some(moved)
}

/// The node the lazy line goes after (a child of the deepest container the line continues), or `None` when the line
/// continues every container of `paragraph` or a container is one this reading does not measure.
pub(super) fn left_containers<'a>(paragraph: Node<'a>, line: &str) -> Option<Node<'a>> {
    let mut chain: Vec<_> = paragraph.ancestors().skip(1).collect();
    chain.reverse();
    let mut cursor = Cursor {
        line,
        at: 0,
        column: 0,
    };
    for (depth, container) in chain.iter().enumerate().skip(1) {
        // A line that leaves an item ends its list too, so the line goes after the list.
        let (continued, top) = match &container.data.borrow().value {
            NodeValue::BlockQuote => (cursor.quote(), depth),
            NodeValue::List(_) => (true, depth),
            NodeValue::Item(list) => (cursor.indent(list.marker_offset + list.padding), depth - 1),
            _ => return None,
        };
        if !continued {
            return chain.get(top).copied();
        }
    }
    None
}

/// The items of list `top` after the one holding `paragraph` start a new list after the lazy line, as micromark
/// reads them once the line ended the list.
pub(super) fn split_list<'a>(arena: &'a comrak::Arena<'a>, top: Node<'a>, paragraph: Node<'a>) {
    let value = top.data.borrow().value.clone();
    if !matches!(value, NodeValue::List(_)) {
        return;
    }
    let Some(item) = paragraph
        .ancestors()
        .find(|node| node.parent().is_some_and(|parent| parent.same_node(top)))
    else {
        return;
    };
    let later: Vec<_> = item.following_siblings().skip(1).collect();
    let (Some(first), Some(moved)) = (later.first(), top.next_sibling()) else {
        return;
    };
    let mut value = value;
    if let (NodeValue::List(list), NodeValue::Item(item)) = (&mut value, &first.data.borrow().value)
    {
        list.start = item.start;
    }
    let rest = arena.alloc(value.into());
    rest.data.borrow_mut().sourcepos = first.data.borrow().sourcepos;
    for node in later {
        node.detach();
        rest.append(node);
    }
    moved.insert_after(rest);
}

/// carve-rs#5733: micromark reads an item that cannot interrupt a paragraph (an empty item, or an ordered item that
/// does not start at 1) as a line of the paragraph the lazy line ended, and a paragraph after it as more of its lines.
struct Continued<'a, 's> {
    arena: &'a comrak::Arena<'a>,
    /// The paragraph still open, if any.
    open: Option<Node<'a>>,
    /// The last node in front of the blocks still to read.
    last: Node<'a>,
    source: (&'s str, &'s [usize]),
}

impl<'a, 's> Continued<'a, 's> {
    fn new(
        arena: &'a comrak::Arena<'a>,
        paragraph: Node<'a>,
        source: (&'s str, &'s [usize]),
    ) -> Self {
        Self {
            arena,
            open: Some(paragraph),
            last: paragraph,
            source,
        }
    }

    /// Reads the blocks after the paragraph while one stays open.
    fn lists(mut self) {
        while let Some(next) = self.last.next_sibling() {
            if continues_list(self.last, next) {
                move_children(next, self.last);
                self.last.data.borrow_mut().sourcepos.end = next.data.borrow().sourcepos.end;
                next.detach();
                continue;
            }
            let Some(open) = self.open else {
                return;
            };
            let adjacent = line_after(open, next);
            let value = next.data.borrow().value.clone();
            match value {
                NodeValue::List(_) => {
                    self.take(next);
                    if !restart(next) {
                        return;
                    }
                }
                NodeValue::Paragraph if adjacent => {
                    open.append(self.arena.alloc(NodeValue::SoftBreak.into()));
                    move_children(next, open);
                    open.data.borrow_mut().sourcepos.end = next.data.borrow().sourcepos.end;
                    next.detach();
                }
                _ => return,
            }
        }
    }

    /// Takes the leading items of `list` an open paragraph continues into.
    fn take(&mut self, list: Node<'a>) {
        while let (Some(open), Some(item)) = (self.open, list.first_child()) {
            if !line_after(open, item) || !interrupts_not(item) {
                return;
            }
            let Some(body) = self.body(item) else {
                return;
            };
            self.join(open, item, body);
            item.detach();
        }
    }

    /// The marker of `item` and the text of its first line after it, when that line reads as paragraph text.
    fn body(&self, item: Node<'a>) -> Option<(String, Lead<'a>)> {
        let (marker, rest) = self.marker_line(item)?;
        let Some(first) = item.first_child() else {
            return Some((marker, Lead::Empty));
        };
        let quotes = item
            .ancestors()
            .filter(|node| matches!(node.data.borrow().value, NodeValue::BlockQuote))
            .count();
        let lead = inline_lead(first, |line| self.quoted(line, quotes)).or_else(|| {
            // Any other block alone on the marker line is its source text.
            let single = item.data.borrow().sourcepos;
            (first.next_sibling().is_none() && single.end.line == single.start.line)
                .then(|| Lead::Raw(rest.trim().to_owned()))
        })?;
        Some((marker, lead))
    }

    /// Whether source line `line` (1-based) carries a `>` marker after its indentation and the markers of the
    /// quotes around the item.
    /// `quotes` is the number of quotes around the item, whose markers come first.
    fn quoted(&self, line: usize, quotes: usize) -> bool {
        let (read, starts) = self.source;
        let Some(text) = line
            .checked_sub(1)
            .and_then(|index| starts.get(index))
            .and_then(|&at| read.get(at..))
        else {
            return false;
        };
        let mut cursor = Cursor {
            line: text,
            at: 0,
            column: 0,
        };
        (0..quotes).all(|_| cursor.quote())
            && text
                .get(cursor.at..)
                .is_some_and(|rest| rest.trim_start_matches([' ', '\t']).starts_with('>'))
    }

    /// The marker of `item` as written and the rest of its line.
    fn marker_line(&self, item: Node<'a>) -> Option<(String, String)> {
        let (read, starts) = self.source;
        let pos = item.data.borrow().sourcepos;
        let line = read.get(*starts.get(pos.start.line.checked_sub(1)?)?..)?;
        let rest = line.get(pos.start.column.checked_sub(1)?..)?;
        let rest = rest.split('\n').next()?;
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        Some((
            rest.get(..=digits)?.to_owned(),
            rest.get(digits + 1..)?.to_owned(),
        ))
    }

    /// Puts the marker and first line of `item` into `open` and its later blocks after it.
    fn join(&mut self, open: Node<'a>, item: Node<'a>, (marker, lead): (String, Lead<'a>)) {
        let mut end = item.data.borrow().sourcepos.end;
        if matches!(lead, Lead::Empty) && marker == "-" {
            // A lone `-` under paragraph text is a setext underline.
            let mut heading = NodeHeading::new(2);
            heading.setext = true;
            let mut data = open.data.borrow_mut();
            data.value = NodeValue::Heading(heading);
            data.sourcepos.end = end;
            self.open = None;
            return;
        }
        let text = |t: String| self.arena.alloc(NodeValue::Text(t.into()).into());
        open.append(self.arena.alloc(NodeValue::SoftBreak.into()));
        match lead {
            Lead::Empty => open.append(text(marker)),
            Lead::Raw(raw) => {
                open.append(text(format!("{marker} {raw}")));
                item.children().for_each(comrak::arena_tree::Node::detach);
            }
            Lead::QuoteHead(paragraph, lines) => {
                open.append(text(format!("{marker} > ")));
                move_lines(paragraph, open, lines);
                // The quote now starts on its first line with a `>`.
                let head = item.data.borrow().sourcepos.start.line;
                end.line = head + lines - 1;
                for node in [Some(paragraph), paragraph.parent()].into_iter().flatten() {
                    node.data.borrow_mut().sourcepos.start.line = head + lines;
                }
                if paragraph.first_child().is_none() {
                    paragraph.detach();
                }
            }
            Lead::Inlines(lead, holder) => {
                open.append(text(format!("{marker} {lead}")));
                move_children(holder, open);
                end = holder.data.borrow().sourcepos.end;
                item.first_child().inspect(|first| first.detach());
            }
        }
        // A paragraph on the next line, after a heading lead, is more text of the same lines.
        if let Some(next) = item.first_child().filter(|&next| {
            matches!(next.data.borrow().value, NodeValue::Paragraph)
                && next.data.borrow().sourcepos.start.line == end.line + 1
        }) {
            open.append(self.arena.alloc(NodeValue::SoftBreak.into()));
            move_children(next, open);
            end = next.data.borrow().sourcepos.end;
            next.detach();
        }
        open.data.borrow_mut().sourcepos.end = end;
        let blocks: Vec<_> = item.children().collect();
        if blocks
            .first()
            .is_some_and(|&block| block.data.borrow().sourcepos.start.line > end.line + 1)
        {
            // The blank line before them now stands inside the item that holds the paragraph.
            loosen(open);
        }
        for &block in &blocks {
            block.detach();
            self.last.insert_after(block);
            self.last = block;
        }
        self.open = match blocks.last() {
            None => Some(open),
            Some(&block) => {
                matches!(block.data.borrow().value, NodeValue::Paragraph).then_some(block)
            }
        };
    }
}

/// The lead of a first block whose inlines read as paragraph text: a paragraph, an open ATX heading, or a quote of
/// one paragraph whose later lines carry no `>` (`quoted` tells by source line).
fn inline_lead(first: Node<'_>, quoted: impl Fn(usize) -> bool) -> Option<Lead<'_>> {
    match &first.data.borrow().value {
        NodeValue::Paragraph => Some(Lead::Inlines(String::new(), first)),
        NodeValue::Heading(heading) if !heading.setext && !heading.closed => Some(Lead::Inlines(
            format!("{} ", "#".repeat(heading.level.into())),
            first,
        )),
        NodeValue::BlockQuote => {
            let inner = first
                .first_child()
                .filter(|inner| matches!(inner.data.borrow().value, NodeValue::Paragraph))?;
            let pos = inner.data.borrow().sourcepos;
            match (pos.start.line + 1..=pos.end.line).find(|&line| quoted(line)) {
                None if inner.next_sibling().is_none() => {
                    Some(Lead::Inlines("> ".to_owned(), inner))
                }
                // Other blocks of the quote stay in it, after the paragraph's lines.
                None => Some(Lead::QuoteHead(inner, pos.end.line - pos.start.line + 1)),
                Some(line) => Some(Lead::QuoteHead(inner, line - pos.start.line)),
            }
        }
        _ => None,
    }
}

/// Moves the inlines of `paragraph` before its `lines`-th line break to the end of `open`; the break goes too.
fn move_lines<'a>(paragraph: Node<'a>, open: Node<'a>, lines: usize) {
    let mut breaks = 0;
    for node in paragraph.children().collect::<Vec<_>>() {
        let line_end = matches!(
            node.data.borrow().value,
            NodeValue::SoftBreak | NodeValue::LineBreak
        );
        node.detach();
        if line_end {
            breaks += 1;
            if breaks == lines {
                return;
            }
        }
        open.append(node);
    }
}

/// How the first line of an item reads as paragraph text after its marker.
enum Lead<'a> {
    Empty,
    /// The inlines of this node, after this text.
    Inlines(String, Node<'a>),
    /// The lines of this quote paragraph before the given count, after `> `: a later line with its own `>` stays in
    /// the quote.
    QuoteHead(Node<'a>, usize),
    /// Its source text.
    Raw(String),
}

/// Whether `list` goes on with the items of `next`, a list of the same kind on the line after it.
fn continues_list(list: Node<'_>, next: Node<'_>) -> bool {
    let (NodeValue::List(a), NodeValue::List(b)) =
        (&list.data.borrow().value, &next.data.borrow().value)
    else {
        return false;
    };
    line_after(list, next)
        && a.list_type == b.list_type
        && a.bullet_char == b.bullet_char
        && a.delimiter == b.delimiter
}

/// The list whose item holds `node` turns loose.
fn loosen(node: Node<'_>) {
    let list = node
        .ancestors()
        .skip(1)
        .find(|n| matches!(n.data.borrow().value, NodeValue::Item(_)))
        .and_then(comrak::arena_tree::Node::parent);
    if let Some(list) = list
        && let NodeValue::List(list) = &mut list.data.borrow_mut().value
    {
        list.tight = false;
    }
}

fn line_after(before: Node<'_>, node: Node<'_>) -> bool {
    node.data.borrow().sourcepos.start.line == before.data.borrow().sourcepos.end.line + 1
}

/// An empty item, or an ordered item that does not start at 1, cannot interrupt a paragraph.
fn interrupts_not(item: Node<'_>) -> bool {
    match &item.data.borrow().value {
        NodeValue::Item(list) => {
            item.first_child().is_none() || list.list_type == ListType::Ordered && list.start != 1
        }
        _ => false,
    }
}

/// `list` after its leading items went into a paragraph: gone when none is left, else starting at its first item.
/// Returns whether it is gone.
fn restart(list: Node<'_>) -> bool {
    let Some(item) = list.first_child() else {
        list.detach();
        return true;
    };
    let (pos, start) = {
        let data = item.data.borrow();
        let start = match &data.value {
            NodeValue::Item(item) => item.start,
            _ => 1,
        };
        (data.sourcepos, start)
    };
    let mut data = list.data.borrow_mut();
    if let NodeValue::List(list) = &mut data.value {
        list.start = start;
    }
    data.sourcepos.start = pos.start;
    false
}

fn move_children<'a>(from: Node<'a>, to: Node<'a>) {
    for node in from.children().collect::<Vec<_>>() {
        node.detach();
        to.append(node);
    }
}

struct Cursor<'l> {
    line: &'l str,
    at: usize,
    column: usize,
}

impl Cursor<'_> {
    fn byte(&self) -> Option<u8> {
        self.line.as_bytes().get(self.at).copied()
    }

    /// Up to three spaces, a `>` and one optional space.
    fn quote(&mut self) -> bool {
        let start = (self.at, self.column);
        while self.byte() == Some(b' ') && self.column - start.1 < 3 {
            self.at += 1;
            self.column += 1;
        }
        if self.byte() != Some(b'>') {
            (self.at, self.column) = start;
            return false;
        }
        self.at += 1;
        self.column += 1;
        if matches!(self.byte(), Some(b' ' | b'\t')) {
            self.at += 1;
            self.column += 1;
        }
        true
    }

    /// `need` columns of indentation, a tab reaching the next multiple of four.
    fn indent(&mut self, need: usize) -> bool {
        let target = self.column + need;
        while self.column < target {
            match self.byte() {
                Some(b' ') => self.column += 1,
                Some(b'\t') => self.column += 4 - self.column % 4,
                _ => return false,
            }
            self.at += 1;
        }
        true
    }
}
