//! carve-rs#5598: micromark reads an attribute line as a flow construct, so the line after it is never a lazy
//! continuation of a container. comrak reads both lines as one paragraph; this finds the containers that line leaves.
use comrak::nodes::{Node, NodeValue};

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
