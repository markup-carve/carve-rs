//! C2-B-067, C2-W-117: what a definition list reads back as where its source loses entries: a marker with nothing behind
//! it opens no entry, and what no term opens is read as the lines of paragraphs. The texts in and behind lost entries are
//! still compared, so they keep their escapes. C2-W-088: a table with a comment in front of its rows, in the same way.

use super::Pool;
use super::attrs::plain_block;
use super::blocks::heading_mark;
use super::inline::{
    bare_content, invisible_text, is_blank_content, is_blank_text, is_line_comment,
    without_end_breaks,
};
use super::node::{N, children, id, is_break, text};
use super::state::{Writer, lose};
use crate::ast::NodeKind;
use crate::hash::{AddrMap, AddrSet};
use crate::view::Arr;
use crate::write::node::kind;
use serde_json::json;
use std::rc::Rc;

#[path = "split_table.rs"]
mod split_table;
pub(super) use split_table::{comments_in_front, is_split_table, report_split_tables};

/// A block of the parse, by the nodes of the tree it holds.
#[derive(Clone)]
pub(super) enum ReadBlock<'t> {
    Whole(N<'t>),
    /// A paragraph or a term of these inlines. The node owns the first of them.
    Leaf(N<'t>, Vec<N<'t>>),
    /// A paragraph or a heading of the tree that a blank line ends behind these inlines.
    Start(N<'t>, Vec<N<'t>>),
    /// A description or a quote of these blocks.
    Container(N<'t>, Vec<Self>),
    /// The entries of the list that stay in one list.
    List(Vec<Self>),
}

#[derive(Default)]
pub(super) struct ReadForm<'t> {
    /// None where the blocks depend on more than the paragraphs of the list, or where the list or the table reads back.
    pub(super) blocks: Option<Vec<ReadBlock<'t>>>,
    lost: Vec<N<'t>>,
    /// Whether every entry opens in the list and stays whole.
    keeps_entries: bool,
    /// Whether the list goes on behind line comments that a blank line takes out of a term.
    goes_on: bool,
    /// The markers and line ends that the parse reads as text, or the comments of a table, which are lost as a whole.
    pub(super) stand_ins: AddrSet<usize>,
}

impl ReadForm<'_> {
    /// Whether a lost list is read as more than the text of its paragraphs: as other blocks, or with a comment in a
    /// line.
    pub(super) fn is_mixed(&self) -> bool {
        !self.keeps_entries
            && (self.blocks.is_none() || self.lost.iter().any(|node| is_comment(*node)))
    }
}

/// What the lists of a tree read back as.
#[derive(Clone, Default)]
pub(super) struct ReadForms<'t> {
    by_list: AddrMap<usize, Rc<ReadForm<'t>>>,
    /// The lists, entries and tables that do not read back, whatever is lost in them.
    pub(super) unread: AddrSet<usize>,
}

/// Reports `list` where no term opens it, and each entry that is read as a line of a paragraph.
pub(super) fn lose_unread_entries<'t>(w: &mut Writer<'t>, list: N<'t>) {
    // Each list of a parse reads back.
    if w.origin == super::Origin::Format || keeps_entries(list) {
        return;
    }
    let form = form(w, list);
    if !is_opened(list) {
        w.read_forms.unread.insert(id(list));
        if form.blocks.is_some() || !first_entry(list).is_some_and(is_term) {
            lose(w, list, None);
        }
    }
    for &node in &form.lost {
        w.read_forms.unread.insert(id(node));
        if !w.is_lost(node) {
            lose(w, node, None);
        }
    }
}

/// The form of the list or table `list`, kept for all rounds: a repair settles only where it meets the same nodes again.
pub(super) fn form<'t>(w: &mut Writer<'t>, list: N<'t>) -> Rc<ReadForm<'t>> {
    if let Some(known) = w.read_forms.by_list.get(&id(list)) {
        return Rc::clone(known);
    }
    let form = Rc::new(if kind(list) == NodeKind::Table {
        split_table::read(w.pool, list)
    } else if keeps_entries(list) {
        ReadForm {
            keeps_entries: true,
            ..ReadForm::default()
        }
    } else {
        EntryReader::read(w.pool, list)
    });
    w.read_forms.by_list.insert(id(list), Rc::clone(&form));
    form
}

/// Whether `node` is a list with lost entries whose lines are read as blocks that its form may not give.
pub(super) fn has_unknown_form<'t>(w: &mut Writer<'t>, node: N<'t>) -> bool {
    if kind(node) != NodeKind::DefinitionList || children(node).is_empty() {
        return false;
    }
    let form = form(w, node);
    form.goes_on || form.blocks.is_none() && !form.keeps_entries
}

fn is_term(entry: N<'_>) -> bool {
    kind(entry) == NodeKind::DefinitionTerm
}

fn is_comment(entry: N<'_>) -> bool {
    kind(entry) == NodeKind::Comment
}

/// Whether the writer leaves `entry` out as a term without content.
fn is_empty_term(entry: N<'_>) -> bool {
    is_term(entry) && is_blank_content(children(entry))
}

/// The entries of `list` that write anything.
fn written_entries(list: N<'_>) -> impl Iterator<Item = N<'_>> {
    children(list).iter().filter(|entry| !is_empty_term(*entry))
}

/// The first entry that is written, past line comments.
fn first_entry(list: N<'_>) -> Option<N<'_>> {
    written_entries(list).find(|entry| !is_line_comment(*entry))
}

fn is_opened(list: N<'_>) -> bool {
    first_entry(list).is_some_and(|first| is_term(first) && !is_unformed(first))
}

/// Whether every entry of `list` opens in it and stays whole.
fn keeps_entries(list: N<'_>) -> bool {
    if first_entry(list).is_some_and(is_comment) {
        return false;
    }
    let mut entries = written_entries(list)
        .filter(|entry| !is_comment(*entry))
        .peekable();
    entries.peek().is_some_and(|first| is_term(*first))
        && entries.all(|entry| !(is_unformed(entry) || is_term(entry) && holds_blank_line(entry)))
}

fn holds_blank_line(leaf: N<'_>) -> bool {
    let nodes = inlines(leaf);
    let visible = || nodes.iter().filter(|node| !is_blank_text(**node));
    (visible().zip(visible().skip(1)))
        .any(|(before, node)| kind(*node) == NodeKind::SoftBreak && is_break(Some(*before)))
}

/// Whether the first of `nodes` that writes anything is a soft break, so nothing stands before the line ending.
fn starts_blank<'t>(nodes: impl IntoIterator<Item = N<'t>>) -> bool {
    (nodes.into_iter().find_map(first_written))
        .is_some_and(|first| kind(first) == NodeKind::SoftBreak)
}

/// The first node that `node` writes anything of: itself, or a node of the content it writes without a mark of its own.
fn first_written(node: N<'_>) -> Option<N<'_>> {
    match bare_content(node) {
        Some(content) => content.iter().find_map(first_written),
        None => (!invisible_text(node)).then_some(node),
    }
}

/// The count of the first `nodes` that write only blank lines, or 0 where nothing stands behind them.
pub(super) fn blank_lines(nodes: &[N<'_>]) -> usize {
    blank_lines_with(nodes, |_| false)
}

/// [`blank_lines`] where a node also writes nothing if `is_left_out` holds for it.
pub(super) fn blank_lines_with(nodes: &[N<'_>], is_left_out: impl Fn(N<'_>) -> bool) -> usize {
    let is_blank =
        |node: N<'_>| kind(node) == NodeKind::SoftBreak || is_blank_text(node) || is_left_out(node);
    let Some(text) = nodes.iter().position(|node| !is_blank(*node)) else {
        return 0;
    };
    let mut blank = nodes.iter().take(text);
    blank
        .rposition(|node| kind(*node) == NodeKind::SoftBreak)
        .map_or(0, |last| last + 1)
}

/// The blocks that the writer writes of `entry`: a paragraph without children and an empty heading are left out.
fn written_blocks(entry: N<'_>) -> impl Iterator<Item = N<'_>> {
    let blocks = (!is_term(entry)).then(|| children(entry));
    (blocks.into_iter().flatten()).filter(|block| match kind(*block) {
        NodeKind::Heading => !is_blank_content(children(*block)),
        NodeKind::Paragraph => !children(*block).is_empty(),
        _ => true,
    })
}

/// Whether nothing stands on the line of the marker of `entry`, which opens an entry only with content.
fn is_unformed(entry: N<'_>) -> bool {
    if is_term(entry) {
        return starts_blank(children(entry));
    }
    written_blocks(entry).next().is_none_or(|first| {
        kind(first) == NodeKind::Paragraph
            && (starts_blank(children(first)) || is_blank_content(children(first)))
            && plain_block(first).is_empty()
    })
}

/// The inlines of `leaf` as they are written: a node without a mark of its own gives its content.
fn inlines(leaf: N<'_>) -> Vec<N<'_>> {
    let mut nodes = Vec::new();
    add_written(children(leaf), &mut nodes);
    nodes
}

fn add_written<'t>(content: Arr<'t>, nodes: &mut Vec<N<'t>>) {
    for node in content {
        match bare_content(node) {
            Some(inner) => add_written(inner, nodes),
            None => nodes.push(node),
        }
    }
}

/// The parts of `nodes` between its blank lines: a soft break behind a break is lost, and its line ending ends the block.
pub(super) fn blank_line_parts<'t>(nodes: &[N<'t>], lost: &mut Vec<N<'t>>) -> Vec<Vec<N<'t>>> {
    let mut parts = Vec::new();
    let mut part = Vec::new();
    let mut before = None;
    for &node in without_end_breaks(nodes) {
        if kind(node) != NodeKind::SoftBreak || !is_break(before) {
            part.push(node);
        } else {
            lost.push(node);
            if !part.is_empty() {
                parts.push(std::mem::take(&mut part));
            }
        }
        if !is_blank_text(node) {
            before = Some(node);
        }
    }
    parts.push(part);
    for part in &mut parts {
        part.truncate(without_end_breaks(part).len());
    }
    parts
}

/// The line comments at the start of `part`, which are blocks behind a blank line, and what stands behind them.
pub(super) fn leading_comments<'t>(part: &[N<'t>]) -> (Vec<ReadBlock<'t>>, Vec<N<'t>>) {
    let mut comments = Vec::new();
    let mut nodes = part.iter().copied().enumerate().peekable();
    let mut start = 0;
    while let Some((at, comment)) = nodes.find(|(_, node)| !invisible_text(*node)) {
        if !is_line_comment(comment) {
            break;
        }
        comments.push(ReadBlock::Whole(comment));
        // The line end behind the comment can stand in a text that goes on.
        let line_end = nodes
            .next_if(|(_, node)| kind(*node) != NodeKind::Text || text(*node).trim().is_empty());
        start = line_end.map_or(at, |(end, _)| end) + 1;
    }
    let behind = part.get(start..).unwrap_or_default().to_vec();
    (comments, behind)
}

fn whole_node<'t>(block: &ReadBlock<'t>) -> Option<N<'t>> {
    match block {
        ReadBlock::Whole(node) => Some(*node),
        _ => None,
    }
}

/// The blocks that later lines are read into, so what follows them in the list is not known here.
fn is_container(block: &ReadBlock<'_>) -> bool {
    match block {
        ReadBlock::Whole(node) => matches!(
            kind(*node),
            NodeKind::List | NodeKind::BlockQuote | NodeKind::DefinitionList
        ),
        ReadBlock::List(..) | ReadBlock::Container(..) => true,
        ReadBlock::Leaf(..) | ReadBlock::Start(..) => false,
    }
}

/// Reads the entries of a list as entries while a term has opened it, and as the lines of paragraphs otherwise.
struct EntryReader<'t> {
    pool: &'t Pool,
    blocks: Vec<ReadBlock<'t>>,
    /// The entries of the list that is open.
    entries: Option<Vec<ReadBlock<'t>>>,
    opened: bool,
    goes_on: bool,
    /// The lines of the paragraph that the next line goes on, and the node that owns them.
    lines: Option<(N<'t>, Vec<N<'t>>)>,
    /// Whether these lines are a paragraph of the tree.
    is_whole: bool,
    lost: Vec<N<'t>>,
    stand_ins: AddrSet<usize>,
}

impl<'t> EntryReader<'t> {
    fn read(pool: &'t Pool, list: N<'t>) -> ReadForm<'t> {
        let mut reader = Self {
            pool,
            blocks: Vec::new(),
            entries: None,
            opened: false,
            goes_on: false,
            lines: None,
            is_whole: false,
            lost: Vec::new(),
            stand_ins: AddrSet::default(),
        };
        if !written_entries(list).all(|entry| reader.entry(entry)) {
            // The comparison takes the list as it stands then, which repairs its texts only where none of it is lost.
            return ReadForm::default();
        }
        reader.end_list();
        reader.end_lines();
        ReadForm {
            blocks: Some(reader.blocks),
            lost: reader.lost,
            keeps_entries: false,
            goes_on: reader.goes_on,
            stand_ins: reader.stand_ins,
        }
    }

    /// A text of `value`, or a soft break.
    fn stand_in(&mut self, value: Option<String>) -> N<'t> {
        let node = value.map_or_else(
            || json!({"type": "soft_break"}),
            |value| json!({"type": "text", "value": value}),
        );
        let node = N::Json(self.pool.json(node));
        self.stand_ins.insert(id(node));
        node
    }

    /// Reads one entry. False where what it is read as is not known.
    fn entry(&mut self, entry: N<'t>) -> bool {
        if self.entries.is_some() {
            return self.entry_of_list(entry);
        }
        if self.lines.is_none() && self.blocks.last().is_some_and(is_container) {
            return false;
        }
        if is_comment(entry) {
            if is_line_comment(entry) {
                self.block(entry);
            } else {
                self.comment_line(entry);
            }
            return true;
        }
        if is_term(entry) && self.lines.is_none() && !is_unformed(entry) {
            self.opened = true;
            self.entries = Some(Vec::new());
            return self.entry_of_list(entry);
        }
        self.entry_line(entry)
    }

    fn entry_of_list(&mut self, entry: N<'t>) -> bool {
        if is_comment(entry) || !is_unformed(entry) {
            self.formed_entry(entry);
            return true;
        }
        match self.entries.as_ref().and_then(|entries| entries.last()) {
            Some(ReadBlock::Container(..)) => self.lazy_line(entry),
            Some(ReadBlock::Whole(above)) if kind(*above) == NodeKind::DefinitionDescription => {
                self.lazy_line(entry)
            }
            Some(ReadBlock::Whole(above)) if is_term(*above) || is_line_comment(*above) => {
                self.end_list();
                self.entry_line(entry)
            }
            _ => false,
        }
    }

    fn formed_entry(&mut self, entry: N<'t>) {
        let mut parts = if is_term(entry) {
            blank_line_parts(&inlines(entry), &mut self.lost)
        } else {
            Vec::new()
        }
        .into_iter();
        let first = parts.next().unwrap_or_default();
        let is_split = parts.as_slice().iter().any(|part| !part.is_empty());
        let read = if is_split {
            ReadBlock::Leaf(entry, first)
        } else {
            ReadBlock::Whole(entry)
        };
        self.entries.get_or_insert_default().push(read);
        if !is_split {
            return;
        }
        // C2-B-067: a line comment behind the blank line is an entry of the list, which only text ends.
        for part in parts.by_ref() {
            let (comments, part) = leading_comments(&part);
            self.lost.extend(comments.iter().filter_map(whole_node));
            self.entries.get_or_insert_default().extend(comments);
            if !part.is_empty() {
                self.end_list();
                self.paragraph(entry, &part);
                break;
            }
        }
        self.goes_on |= self.entries.is_some();
        for part in parts {
            self.paragraph(entry, &part);
        }
    }

    /// C2-B-024: a bare marker goes on the paragraph that ends the description above it, and the list stays open.
    fn lazy_line(&mut self, entry: N<'t>) -> bool {
        self.lost.push(entry);
        self.lose_end_breaks(entry);
        let above = self.entries.as_mut().and_then(Vec::pop);
        let Some((above, mut blocks)) = above.and_then(container) else {
            return false;
        };
        if !self.lazily(&mut blocks, entry) {
            return false;
        }
        blocks.extend(written_blocks(entry).skip(1).map(ReadBlock::Whole));
        (self.entries.get_or_insert_default()).push(ReadBlock::Container(above, blocks));
        true
    }

    /// Adds the marker of `entry` to the paragraph that ends `blocks`, also at the end of quotes. False without one.
    fn lazily(&mut self, blocks: &mut Vec<ReadBlock<'t>>, entry: N<'t>) -> bool {
        let (owner, mut lines) = match blocks.pop() {
            Some(ReadBlock::Leaf(owner, lines)) => (owner, lines),
            Some(ReadBlock::Whole(last)) if kind(last) == NodeKind::Paragraph => {
                (last, inlines(last))
            }
            last => {
                let Some((quote, mut inner)) = last.and_then(container) else {
                    return false;
                };
                let is_read = kind(quote) == NodeKind::BlockQuote && self.lazily(&mut inner, entry);
                blocks.push(ReadBlock::Container(quote, inner));
                return is_read;
            }
        };
        blocks.extend(self.attribute_line(owner, &lines));
        self.lose_blank_lines(&mut lines);
        lines.truncate(without_end_breaks(&lines).len());
        if lines.is_empty() {
            return false;
        }
        let rest = self.marker_line(entry, &mut lines);
        blocks.push(ReadBlock::Leaf(owner, lines));
        for (comments, part) in rest.into_iter().map(|part| leading_comments(&part)) {
            blocks.extend(comments);
            if !part.is_empty() {
                blocks.push(ReadBlock::Leaf(entry, part));
            }
        }
        true
    }

    /// A braced comment starts a paragraph, which the next entry goes on, or stands in the line below another one.
    fn comment_line(&mut self, comment: N<'t>) {
        self.lost.push(comment);
        let above = self.lines.take_if(|(_, lines)| {
            !self.is_whole && lines.last().is_some_and(|last| is_comment(*last))
        });
        let Some((owner, mut lines)) = above else {
            return self.paragraph(comment, &[comment]);
        };
        lines.extend([self.stand_in(None), comment]);
        self.lines = Some((owner, lines));
    }

    fn entry_line(&mut self, entry: N<'t>) -> bool {
        if self.opened {
            self.lost.push(entry);
        }
        self.lose_end_breaks(entry);
        if marker_content(entry).is_none() {
            return false;
        }
        let (owner, mut lines) = self.lines.take().unwrap_or((entry, Vec::new()));
        if self.is_whole {
            self.lose_blank_lines(&mut lines);
        }
        let rest = self.marker_line(entry, &mut lines);
        self.lines = Some((owner, lines));
        self.is_whole = false;
        for part in rest {
            self.paragraph(entry, &part);
        }
        for child in written_blocks(entry).skip(1) {
            self.block(child);
        }
        true
    }

    /// The attributes of `paragraph` where a blank line follows them, so they are read as a paragraph.
    fn attribute_line(&mut self, paragraph: N<'t>, lines: &[N<'t>]) -> Option<ReadBlock<'t>> {
        if blank_lines(lines) == 0 || kind(paragraph) != NodeKind::Paragraph {
            return None;
        }
        let block = plain_block(paragraph);
        let line = (!block.is_empty()).then(|| self.stand_in(Some(block)))?;
        Some(ReadBlock::Leaf(paragraph, vec![line]))
    }

    /// The breaks before the first text of `lines` are lost: its blank lines belong to no paragraph.
    fn lose_blank_lines(&mut self, lines: &mut Vec<N<'t>>) {
        let blank = blank_lines(lines);
        let breaks = lines.drain(..blank);
        self.lost
            .extend(breaks.filter(|node| kind(*node) == NodeKind::SoftBreak));
    }

    /// The soft breaks at the end of its line are lost: nothing of them stands in the source.
    fn lose_end_breaks(&mut self, entry: N<'t>) {
        let leaf = if is_term(entry) {
            Some(entry)
        } else {
            written_blocks(entry)
                .next()
                .filter(|first| matches!(kind(*first), NodeKind::Paragraph | NodeKind::Heading))
        };
        let nodes = leaf.map(inlines).unwrap_or_default();
        let behind = nodes
            .get(without_end_breaks(&nodes).len()..)
            .unwrap_or_default();
        let breaks = behind.iter().filter(|n| kind(**n) == NodeKind::SoftBreak);
        self.lost.extend(breaks);
    }

    /// Adds the marker of `entry` and the content behind it to `lines`. Returns the content behind its blank lines.
    fn marker_line(&mut self, entry: N<'t>, lines: &mut Vec<N<'t>>) -> Vec<Vec<N<'t>>> {
        let (lead, mut content) = marker_content(entry).unwrap_or_default();
        if lead.starts_with(" {") {
            // The content stands in the line below its attributes.
            content.insert(0, self.stand_in(None));
        }
        let mut parts = blank_line_parts(&content, &mut self.lost);
        let written = parts.remove(0);
        let mark = if is_term(entry) { "::" } else { ":" };
        let pad = if written.is_empty() || starts_blank(written.iter().copied()) {
            ""
        } else {
            " "
        };
        // A hard break at the end of the line above is its line ending.
        if lines
            .last()
            .is_some_and(|last| kind(*last) != NodeKind::HardBreak)
        {
            lines.push(self.stand_in(None));
        }
        lines.push(self.stand_in(Some(format!("{mark}{lead}{pad}"))));
        lines.extend(written);
        parts
    }

    /// Starts a paragraph of the lines `part`, which the next entry goes on.
    fn paragraph(&mut self, owner: N<'t>, part: &[N<'t>]) {
        self.end_lines();
        let (comments, part) = leading_comments(part);
        self.blocks.extend(comments);
        if !part.is_empty() {
            self.lines = Some((owner, part));
            self.is_whole = false;
        }
    }

    fn block(&mut self, node: N<'t>) {
        self.end_lines();
        if kind(node) != NodeKind::Paragraph {
            self.blocks.push(ReadBlock::Whole(node));
        } else if !is_blank_content(children(node)) {
            let mut lines = without_end_breaks(&inlines(node)).to_vec();
            let attributes = self.attribute_line(node, &lines);
            self.is_whole = attributes.is_none();
            if !self.is_whole {
                self.blocks.extend(attributes);
                self.lose_blank_lines(&mut lines);
            }
            self.lines = Some((node, lines));
        }
    }

    fn end_list(&mut self) {
        if let Some(entries) = self.entries.take() {
            self.blocks.push(ReadBlock::List(entries));
        }
    }

    fn end_lines(&mut self) {
        if let Some((owner, lines)) = self.lines.take() {
            self.blocks.push(if self.is_whole {
                ReadBlock::Whole(owner)
            } else {
                ReadBlock::Leaf(owner, lines)
            });
        }
    }
}

/// What `entry` writes on the line of its marker: quote marks, a heading mark or an attribute block, and the content behind them. None
/// where that line is no text of a paragraph, or where a quote goes on in the next line, which opens it.
fn marker_content(entry: N<'_>) -> Option<(String, Vec<N<'_>>)> {
    if is_term(entry) {
        return Some((String::new(), inlines(entry)));
    }
    let Some(mut first) = written_blocks(entry).next() else {
        return Some(Default::default());
    };
    let mut lead = String::new();
    while kind(first) == NodeKind::BlockQuote
        && children(first).len() == 1
        && plain_block(first).is_empty()
    {
        first = children(first).first()?;
        lead.push_str(" >");
    }
    let block = plain_block(first);
    if kind(first) == NodeKind::Heading && block.is_empty() {
        lead.push(' ');
        lead.push_str(&heading_mark(first));
    } else if kind(first) != NodeKind::Paragraph {
        return None;
    }
    let content = inlines(first);
    if lead.starts_with(" >") {
        let is_line = block.is_empty() && !content.iter().any(|node| is_break(Some(*node)));
        return is_line.then_some((lead, content));
    }
    if !block.is_empty() {
        lead = format!(" {block}");
    }
    Some((lead, content))
}

fn container(entry: ReadBlock<'_>) -> Option<(N<'_>, Vec<ReadBlock<'_>>)> {
    match entry {
        ReadBlock::Container(node, blocks) => Some((node, blocks)),
        ReadBlock::Whole(node) => {
            Some((node, written_blocks(node).map(ReadBlock::Whole).collect()))
        }
        _ => None,
    }
}
