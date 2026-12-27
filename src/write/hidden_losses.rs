//! C2-W-117: values that a line comment or a line feed changes where the read-back comparison does not reach them,
//! because another loss before them leaves the tree and the parse without a common place.

use super::cell_rows::{CellRows, ends_in_backslash};
use super::claim_lines::class_breaks;
use super::code_value::join_blank_lines;
use super::flatten::holds_break;
use super::hard_break_div::uses_hard_break_opener;
use super::independent_losses::node_key;
use super::inline::is_line_comment;
use super::node::{children, has, id, s, text};
use super::state::{Writer, lose, lose_at};
use crate::ast::NodeKind;
use crate::hash::{AddrMap, AddrSet};
use crate::view::{Arr, V};
use crate::write::node::{for_each_slot, kind};
use std::borrow::Cow;
use std::collections::HashMap;

/// Reports each line comment that takes the content behind it into its value, each text that such a comment takes
/// (C2-I-024), each text that holds a line feed, which reads back as two nodes, and each break that the written source
/// holds as a space, as another line or not at all. `readback` gives the tree that the written source reads back as.
pub(super) fn report<'r>(w: &mut Writer<'_>, root: V<'_>, readback: &dyn Fn() -> Option<V<'r>>) {
    if w.sp.losses.is_empty() {
        return;
    }
    let lost_nodes =
        w.sp.losses
            .iter()
            .filter(|loss| loss.code == "structure-unspellable")
            .filter_map(|loss| loss.node)
            // The writer still writes the content of a definition list that does not read back, so the scan enters it.
            .filter(|node| !w.read_forms.unread.contains(node))
            .collect();
    let lost_titles =
        w.sp.losses
            .iter()
            .filter(|loss| loss.step.as_deref() == Some("/title"))
            .filter_map(|loss| loss.node)
            .collect();
    let mut scan = Scan {
        lost_nodes,
        lost_titles,
        comment: None,
        behind_comment: false,
        blanks: Vec::new(),
        tail: String::new(),
        behind_cr: BehindCr::No,
        end_breaks: Vec::new(),
        behind_slash: false,
        delimited_cells: AddrSet::default(),
        delimited: None,
        quoted: Vec::new(),
    };
    let mut pending = vec![Step::Enter(root, Line::default())];
    while let Some(step) = pending.pop() {
        match step {
            Step::Enter(node, line) => {
                scan.enter(w, node, line);
                let from = pending.len();
                let line = scan.below(w, node, line);
                scan.lose_crossed(w, node);
                scan.push_content(node, line, &mut pending);
                pending.get_mut(from..).unwrap_or_default().reverse();
            }
            Step::Close(node) => scan.close(w, node),
        }
    }
    lose_unread(w, &scan.quoted, readback);
}

/// C2-W-117: reports the `quoted` texts that read back changed, and those of each value that the written source does not
/// give as often as the tree, except in a table that it gives as often.
fn lose_unread<'t, 'r>(
    w: &mut Writer<'_>,
    quoted: &[Quoted<'t>],
    readback: &dyn Fn() -> Option<V<'r>>,
) {
    if quoted.is_empty() {
        return;
    }
    let read = readback();
    let mut missing: HashMap<Cow<'_, str>, usize> = HashMap::new();
    for Quoted { node, .. } in quoted {
        *missing.entry(read_value(text(*node))).or_default() += 1;
    }
    for_each_below(read, &mut |node| {
        if kind(node) == NodeKind::Text
            && let Some(count) = missing.get_mut(text(node))
        {
            *count = count.saturating_sub(1);
        }
    });
    let is_missing = |value: &str| missing.get(value).is_some_and(|count| *count > 0);
    let (changed, unread): (Vec<_>, Vec<_>) = quoted
        .iter()
        .filter(|quoted| {
            let value = text(quoted.node);
            let read = read_value(value);
            read != value || is_missing(&read)
        })
        .partition(|quoted| read_value(text(quoted.node)) != text(quoted.node));
    let whole = if unread.is_empty() {
        AddrSet::default()
    } else {
        whole_tables(quoted, read)
    };
    let lost = unread
        .into_iter()
        .filter(|quoted| !whole.contains(&id(quoted.table)));
    for Quoted { node, .. } in changed.into_iter().chain(lost) {
        lose_at(w, *node, Some("value"), text(*node).find('\n'));
    }
}

/// The tables of `quoted` that `readback` gives as often as they stand there.
fn whole_tables(quoted: &[Quoted<'_>], readback: Option<V<'_>>) -> AddrSet<usize> {
    let mut tables: AddrMap<usize, String> = AddrMap::default();
    for Quoted { table, .. } in quoted {
        tables
            .entry(id(*table))
            .or_insert_with(|| node_key(*table, true));
    }
    let mut missing: HashMap<&str, usize> = HashMap::new();
    for key in tables.values() {
        *missing.entry(key).or_default() += 1;
    }
    for_each_below(readback, &mut |node| {
        if kind(node) == NodeKind::Table
            && let Some(count) = missing.get_mut(node_key(node, false).as_str())
        {
            *count = count.saturating_sub(1);
        }
    });
    let whole = tables
        .iter()
        .filter(|(_, key)| missing.get(key.as_str()) == Some(&0));
    whole.map(|(table, _)| *table).collect()
}

fn for_each_below<'r>(root: Option<V<'r>>, visit: &mut dyn FnMut(V<'r>)) {
    let mut pending: Vec<V<'r>> = root.into_iter().collect();
    while let Some(node) = pending.pop() {
        visit(node);
        for_each_slot(node, false, &mut |nodes, _, _| pending.extend(nodes.iter()));
    }
}

/// The value that a quoted cell with `value` reads back as: a CR LF is a line end, a lone CR is not (C2-B-010), and
/// U+0000 is U+FFFD (C2-B-218).
pub(super) fn read_value(value: &str) -> Cow<'_, str> {
    if !value.contains(['\r', '\0']) {
        return value.into();
    }
    let lines = value.replace("\r\n", "\n");
    lines.replace('\0', "\u{FFFD}").into()
}

/// The line that the content of `node` stands on, which itself stands on `line`.
fn line_below(w: &mut Writer<'_>, node: V<'_>, line: Line) -> Line {
    let inline = line.inline || super::node::is_inline_parent(node);
    match kind(node) {
        NodeKind::Line => Line {
            bare_breaks: true,
            within: Within::LineBlock,
            inline,
            ..line
        },
        // C2-B-184: a hard-break block turns no row of a table into a break.
        NodeKind::TableCell => {
            let rows = w.sources.cell_rows.get(&id(node)).copied();
            let CellRows { recorded, joined } = rows.unwrap_or_default();
            let paragraph = children(node)
                .single()
                .is_some_and(|block| kind(block) == NodeKind::CellParagraph);
            let rows = match (paragraph, recorded) {
                (false, _) => Rows::None,
                (true, false) => Rows::Broken,
                (true, true) => Rows::Recorded,
            };
            Line {
                within: if joined { Within::Cell } else { Within::Flow },
                rows,
                inline,
                ..Line::default()
            }
        }
        NodeKind::Div => Line {
            bare_breaks: line.bare_breaks || uses_hard_break_opener(w, node),
            class_breaks: line.class_breaks || class_breaks(node) != 0,
            inline,
            ..line
        },
        _ => Line { inline, ..line },
    }
}

/// The source line that a node stands on.
#[derive(Clone, Copy, Default)]
struct Line {
    /// A hard break is written as a line feed alone.
    bare_breaks: bool,
    /// C2-A-068: a hard break directly behind a line comment is written as a line feed alone.
    class_breaks: bool,
    within: Within,
    rows: Rows,
    /// The node stands in inline content, so what is behind it does not start the line.
    inline: bool,
}

/// What a line stands in where a break is no break.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Within {
    #[default]
    Flow,
    /// C2-B-135: a line block, where percent signs are text and a soft break starts another line.
    LineBlock,
    /// C2-W-067: a table cell with a row that holds two lines of its content, where a soft break is a space.
    Cell,
    /// C2-W-066: a cell of a delimited table, which keeps its line feeds in quotes.
    Quotes,
}

/// The rows of the table cell that a line stands in.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Rows {
    /// No cell, or one whose blocks are written as one line of text.
    #[default]
    None,
    /// C2-L-035: a hard break ends a row and splits the marks around it.
    Broken,
    /// C2-W-067: as `Broken`, and a row also ends where the sidecar says so.
    Recorded,
}

/// Stands in a tail for a node or a character that is neither blank nor a percent sign.
const FILLED: char = 'x';

enum Step<'t> {
    Enter(V<'t>, Line),
    /// The writer ends the content of the node, with a mark of its own or with the line.
    Close(V<'t>),
}

/// A comment that is open at the current place of the line.
enum Comment<'t> {
    /// The comment node that the next written character changes.
    Node(V<'t>),
    /// A comment that already took content, or one that raw text opened.
    Other,
}

/// Whether the written line ends in a lone CR, and the soft break behind it that nothing follows yet.
enum BehindCr<'t> {
    No,
    Line,
    Break(V<'t>),
}

struct Scan<'t> {
    lost_nodes: AddrSet<usize>,
    /// The nodes whose title is left out, with all it holds.
    lost_titles: AddrSet<usize>,
    comment: Option<Comment<'t>>,
    /// Whether the node before this place is a line comment.
    behind_comment: bool,
    /// Blank texts in the comment, which it takes only with content behind them (C2-I-002).
    blanks: Vec<V<'t>>,
    /// The end of the written text before this place, where the marks of a comment can be split.
    tail: String,
    /// C2-W-016: a CR takes the soft break at the end of the content into its line ending.
    behind_cr: BehindCr<'t>,
    /// The breaks with nothing written behind them yet, which the end of the content takes.
    end_breaks: Vec<V<'t>>,
    /// Whether the node before this place is a line comment that ends in a backslash, which takes the one of a hard
    /// break behind it.
    behind_slash: bool,
    /// The cells of the delimited tables entered.
    delimited_cells: AddrSet<usize>,
    /// The last of these tables, which holds no other table.
    delimited: Option<V<'t>>,
    /// The texts with a line feed in these cells.
    quoted: Vec<Quoted<'t>>,
}

/// A text of a delimited table.
struct Quoted<'t> {
    node: V<'t>,
    table: V<'t>,
}

impl<'t> Scan<'t> {
    /// The line that the content of `node` stands on, which itself stands on `line`.
    fn below(&mut self, w: &mut Writer<'_>, node: V<'t>, line: Line) -> Line {
        match kind(node) {
            NodeKind::Table if w.sources.delimited_tables.contains(&id(node)) => {
                let rows = children(node).iter().flat_map(children);
                self.delimited_cells.extend(rows.flat_map(children).map(id));
                self.delimited = Some(node);
            }
            NodeKind::TableCell if self.delimited_cells.contains(&id(node)) => {
                let inline = line.inline || super::node::is_inline_parent(node);
                return Line {
                    within: Within::Quotes,
                    inline,
                    ..line
                };
            }
            _ => {}
        }
        line_below(w, node, line)
    }

    fn is_lost(&self, node: V<'t>) -> bool {
        self.lost_nodes.contains(&id(node))
    }

    /// C2-A-175, C2-X-023: whether `node` is written as its content alone.
    fn is_transparent(&self, node: V<'t>) -> bool {
        matches!(kind(node), NodeKind::SmallCaps | NodeKind::InlineExtension) && self.is_lost(node)
    }

    /// C2-X-023: whether `node` is written as its source form, which holds none of its slots.
    fn is_source(&self, node: V<'t>) -> bool {
        kind(node) == NodeKind::InlineExtension && has(node, "source") && !self.is_lost(node)
    }

    fn is_written(&self, node: V<'t>, slot: &str) -> bool {
        is_written_slot(node, slot)
            && !(slot.starts_with("title") && self.lost_titles.contains(&id(node)))
    }

    /// The first child of `node` that holds a line comment open up to the closer of the node.
    fn open_comment(&self, node: V<'t>) -> Option<usize> {
        let kids = children(node);
        let mut open = None;
        for (at, child) in (0..kids.len()).rev().zip(kids.iter().rev()) {
            let opens = match kind(child) {
                NodeKind::Comment => is_line_comment(child) && !self.is_lost(child),
                NodeKind::CitationGroup => {
                    let last_line = s(child, "raw").and_then(|raw| raw.rsplit('\n').next());
                    last_line
                        .is_some_and(|raw| !crate::inline::line_comment_openers(raw).is_empty())
                }
                _ => self.open_comment(child).is_some(),
            };
            if opens {
                open = Some(at);
            }
            if ends_line(child) {
                break;
            }
        }
        open
    }

    /// C2-W-124: below a node that does not read back only the node is reported, unless it is written as its content or
    /// a comment takes it in.
    fn push_content(&self, node: V<'t>, line: Line, pending: &mut Vec<Step<'t>>) {
        let transparent = self.is_transparent(node);
        let stands_for_content =
            !transparent && kind(node) != NodeKind::Ruby && self.comment.is_none();
        if self.is_source(node) || writes_nothing(node) {
            return;
        }
        if self.is_lost(node) && stands_for_content {
            self.push_lost(node, line, pending);
            return;
        }
        let falls_back = transparent && has(node, "fallback");
        for_each_slot(node, false, &mut |nodes, path, _| {
            if path.starts_with("fallback") != falls_back || !self.is_written(node, path) {
                return;
            }
            // A comment of its own block takes nothing from the block behind it.
            let blocks = holds_blocks(node) && (path == "children" || path.starts_with("fallback"));
            let written = nodes
                .iter()
                .filter(|child| !blocks || kind(*child) != NodeKind::Comment);
            pending.extend(written.map(|child| Step::Enter(child, line)));
            if !transparent {
                pending.push(Step::Close(node));
            }
        });
    }

    /// The content of the lost `node` that the writer still wrote.
    fn push_lost(&self, node: V<'t>, line: Line, pending: &mut Vec<Step<'t>>) {
        if line.rows != Rows::None && holds_break(node) {
            push_split_mark(node, line, pending);
            return;
        }
        // C2-I-024: the comment at its end takes the closer, so the content from there on is not what is written.
        if let Some(from) = self.open_comment(node) {
            let behind = children(node).iter().skip(from);
            pending.extend(behind.map(|child| Step::Enter(child, line)));
            pending.push(Step::Close(node));
        }
    }

    fn enter(&mut self, w: &mut Writer<'_>, node: V<'t>, line: Line) {
        let before = std::mem::take(&mut self.tail);
        if line.rows == Rows::Recorded && starts_row(w, node) {
            self.end_line();
        }
        self.pass_cr(node);
        self.pass_break(w, node, line);
        match kind(node) {
            NodeKind::SoftBreak | NodeKind::HardBreak => self.enter_break(w, node, line),
            NodeKind::Text => {
                self.text(w, node, line);
                // The writer escapes a percent sign of a text that would open a comment with what follows it.
                self.tail = tail(&before, &text(node).replace('%', "x"));
            }
            NodeKind::CitationGroup => self.raw(w, s(node, "raw").unwrap_or(""), &before, line),
            NodeKind::Comment
                // Between inline nodes a block comment is written as a line comment too.
                if is_line_comment(node)
                    && (line.inline || s(node, "form") == Some("line"))
                    && line.within != Within::LineBlock =>
            {
                if self.comment.is_some() {
                    self.take_node(w, node);
                } else {
                    self.comment = Some(Comment::Node(node));
                }
            }
            _ if self.is_transparent(node) || writes_nothing(node) => self.tail = before,
            _ => self.enter_written(w, node, line),
        }
        self.behind_comment = is_line_comment(node);
        self.behind_slash = ends_in_backslash(node);
    }

    /// A comment takes the backslash of a hard break, and ends with the line that the break ends.
    fn enter_break(&mut self, w: &mut Writer<'_>, node: V<'t>, line: Line) {
        if kind(node) == NodeKind::HardBreak
            && !line.bare_breaks
            && !(line.class_breaks && self.behind_comment)
        {
            self.take_node(w, node);
        }
        if line.within == Within::Cell && !self.ends_row(w, node, line) {
            self.tail = " ".into();
        } else {
            self.end_line();
        }
    }

    /// C2-L-035: whether the break `node` of a cell ends its row.
    fn ends_row(&self, w: &Writer<'_>, node: V<'t>, line: Line) -> bool {
        line.rows != Rows::None
            && kind(node) == NodeKind::HardBreak
            && !self.behind_slash
            && !w.sources.held_breaks.contains(&id(node))
    }

    fn enter_written(&mut self, w: &mut Writer<'_>, node: V<'t>, line: Line) {
        if line.inline {
            self.take_node(w, node);
        } else {
            self.continue_comment(w);
        }
        if self.holds_line_feed(node) {
            self.end_line();
        }
        if line.inline {
            self.tail.push(FILLED);
        }
    }

    /// An open comment takes the marks of `node`, so the node is gone.
    fn take_node(&mut self, w: &mut Writer<'_>, node: V<'t>) {
        if self.comment.is_some() {
            self.continue_comment(w);
            lose(w, node, None);
        }
    }

    /// Reports a soft break that the written line holds as a space (C2-W-067) or as a new line of a line block
    /// (C2-W-124). At the end of the content it writes nothing.
    fn pass_break(&mut self, w: &mut Writer<'_>, node: V<'t>, line: Line) {
        match kind(node) {
            NodeKind::SoftBreak if line.within != Within::Flow => lose(w, node, None),
            NodeKind::SoftBreak => self.end_breaks.push(node),
            NodeKind::Text if crate::chars::is_blank_line(text(node)) => {}
            _ if self.is_transparent(node) || writes_nothing(node) => {}
            _ => self.end_breaks.clear(),
        }
    }

    /// A pair or a bracket over two lines of a line block is gone, and so is each pair in it that holds a break or a
    /// line feed and each of its breaks (C2-W-124). `line` holds them.
    fn lose_crossed(&mut self, w: &mut Writer<'_>, line: V<'t>) {
        if kind(line) != NodeKind::Line {
            return;
        }
        // The pairs around the current place, `None` where a pair is reported.
        let mut around: Vec<Option<V<'t>>> = Vec::new();
        let mut escaped = AddrSet::default();
        let mut pending = Vec::new();
        self.push_written(line, &mut pending, &mut escaped);
        while let Some(step) = pending.pop() {
            let Some(node) = step else {
                around.pop();
                continue;
            };
            let is_break = super::node::is_break(Some(node));
            let is_span = is_broken_span(node);
            if is_break || is_span || (kind(node) == NodeKind::Text && text(node).contains('\n')) {
                let pairs = around.iter_mut().rev().map_while(Option::take);
                for lost in pairs.chain(is_span.then_some(node)) {
                    lose(w, lost, None);
                    self.lost_nodes.insert(id(lost));
                }
            }
            if is_break {
                if around.is_empty() {
                    continue;
                }
                // C2-A-069: a hard break that keeps its backslash reads back at the end of its line.
                if !escaped.contains(&id(node)) {
                    lose(w, node, None);
                }
                continue;
            }
            if is_marked(node) {
                around.push(Some(node));
                pending.push(None);
            }
            self.push_written(node, &mut pending, &mut escaped);
        }
    }

    /// Adds the inline content that the source of `node` holds, and its hard breaks with a backslash to `escaped`.
    fn push_written(
        &self,
        node: V<'t>,
        pending: &mut Vec<Option<V<'t>>>,
        escaped: &mut AddrSet<usize>,
    ) {
        if self.is_source(node) {
            return;
        }
        let from = pending.len();
        let falls_back = self.is_transparent(node) && has(node, "fallback");
        for_each_slot(node, false, &mut |nodes, path, _| {
            if path.starts_with("fallback") == falls_back && self.is_written(node, path) {
                pending.extend(nodes.iter().map(Some));
                let breaks = nodes.iter().enumerate();
                let kept = breaks.filter(|&(at, n)| {
                    kind(n) == NodeKind::HardBreak && keeps_backslash(nodes, at)
                });
                escaped.extend(kept.map(|(_, n)| id(n)));
            }
        });
        pending.get_mut(from..).unwrap_or_default().reverse();
    }

    fn pass_cr(&mut self, node: V<'t>) {
        self.behind_cr = match (kind(node), &self.behind_cr) {
            (NodeKind::Text, _) if text(node).trim_end_matches([' ', '\t']).ends_with('\r') => {
                BehindCr::Line
            }
            (NodeKind::Text, _) if !text(node).is_empty() => BehindCr::No,
            (NodeKind::SoftBreak, BehindCr::Line) => BehindCr::Break(node),
            (NodeKind::SoftBreak, BehindCr::Break(_)) => return,
            _ if self.is_transparent(node) || writes_nothing(node) => return,
            (NodeKind::Text, _) => return,
            _ => BehindCr::No,
        };
    }

    fn text(&mut self, w: &mut Writer<'_>, node: V<'t>, line: Line) {
        let value = text(node);
        let in_comment = self.comment.is_some();
        if let Some(at) = value.find('\n') {
            if line.within == Within::Quotes
                && let Some(table) = self.delimited
            {
                self.quoted.push(Quoted { node, table });
            } else {
                lose_at(w, node, Some("value"), Some(at));
            }
        } else if in_comment && crate::chars::is_blank_line(value) {
            self.blanks.push(node);
            return;
        }
        self.pass(w, value);
        if in_comment {
            lose_at(w, node, Some("value"), Some(0));
        }
    }

    /// Whether the source of a node without written slots goes on in the next line, where no comment is open.
    fn holds_line_feed(&self, node: V<'t>) -> bool {
        let body = if self.is_source(node) {
            node.get("source").and_then(|source| s(source, "body"))
        } else {
            s(node, "value")
        };
        body.is_some_and(|body| body.contains('\n'))
    }

    /// C2-I-023: raw text can open a comment behind a blank or at the start of a line, also with a percent sign at the
    /// end of the text before it.
    fn raw(&mut self, w: &mut Writer<'_>, raw: &str, before: &str, line: Line) {
        self.pass(w, raw);
        let (before, last_line) = raw
            .rsplit_once('\n')
            .map_or((before, raw), |(_, last)| ("", last));
        let openers = crate::inline::line_comment_openers(&format!("{before}{last_line}"));
        // Both percent signs of an opener inside `before` are text.
        if line.within != Within::LineBlock && openers.iter().any(|at| at + 1 >= before.len()) {
            self.comment = Some(Comment::Other);
        }
        self.tail = tail(before, raw);
    }

    /// A comment takes the closer of a span too, and what follows it. The marks of a ruby are part of its loss.
    fn close(&mut self, w: &mut Writer<'_>, node: V<'t>) {
        self.behind_comment = false;
        let k = kind(node);
        let breaks = std::mem::take(&mut self.end_breaks);
        let closes = super::grammar::delimiter(k).is_some() || super::grammar::bracket_barrier(k);
        for node in breaks.into_iter().filter(|_| !closes) {
            lose(w, node, None);
        }
        if closes {
            // C2-I-024: the pair is gone too, which a loss inside it hides from the read-back comparison.
            if self.comment.is_some() {
                lose(w, node, None);
            }
            self.continue_comment(w);
            self.behind_slash = false;
            self.behind_cr = BehindCr::No;
        } else if k == NodeKind::Ruby {
            self.behind_cr = BehindCr::No;
            self.comment = self.comment.take().map(|_| Comment::Other);
        } else {
            if let BehindCr::Break(node) = std::mem::replace(&mut self.behind_cr, BehindCr::No) {
                lose(w, node, None);
            }
            self.end_line();
        }
        self.tail = FILLED.into();
    }

    /// The written text `value` follows. Blanks before a line end change no comment (C2-I-002).
    fn pass(&mut self, w: &mut Writer<'_>, value: &str) {
        let line = value.split('\n').next().unwrap_or(value);
        if !crate::chars::is_blank_line(line) {
            self.continue_comment(w);
        }
        if line.len() < value.len() {
            self.end_line();
        }
    }

    fn end_line(&mut self) {
        self.comment = None;
        self.blanks.clear();
    }

    fn continue_comment(&mut self, w: &mut Writer<'_>) {
        for blank in std::mem::take(&mut self.blanks) {
            lose_at(w, blank, Some("value"), Some(0));
        }
        if let Some(Comment::Node(comment)) = self.comment {
            lose(w, comment, Some("value"));
            self.comment = Some(Comment::Other);
        }
    }
}

/// C2-W-067: the content of a mark that the writer closed before each hard break in it.
fn push_split_mark<'t>(node: V<'t>, line: Line, pending: &mut Vec<Step<'t>>) {
    let mut open = false;
    for child in children(node) {
        let breaks = kind(child) == NodeKind::HardBreak;
        if breaks && open {
            pending.push(Step::Close(node));
        }
        open = !breaks;
        pending.push(Step::Enter(child, line));
    }
    if open {
        pending.push(Step::Close(node));
    }
}

/// Whether a recorded continuation row starts at or inside `node`.
fn starts_row(w: &Writer<'_>, node: V<'_>) -> bool {
    let node = id(node);
    w.wrap_starts
        .as_ref()
        .is_some_and(|starts| starts.contains(&node))
        || w.wrap_points
            .as_ref()
            .is_some_and(|points| points.contains_key(&node))
}

/// Whether the source of the inline `node` holds a line end.
fn ends_line(node: V<'_>) -> bool {
    matches!(kind(node), NodeKind::SoftBreak | NodeKind::HardBreak)
        || ["value", "raw"]
            .iter()
            .any(|field| s(node, field).is_some_and(|value| value.contains('\n')))
        || children(node).iter().any(ends_line)
}

/// The slots with no place in the source, and the content of an include, which its target holds.
pub(super) fn is_written_slot(node: V<'_>, path: &str) -> bool {
    let unwritten = path.starts_with("metadata") || path == "longDescription" || path == "short";
    !unwritten
        && match kind(node) {
            NodeKind::CitationGroup => false,
            NodeKind::CodeBlock => path != "title",
            NodeKind::Include => path == "caption",
            _ => true,
        }
}

fn holds_blocks(node: V<'_>) -> bool {
    !super::node::is_inline_parent(node)
        && !matches!(kind(node), NodeKind::Ruby | NodeKind::RubyPair)
}

/// Whether a hard break at `at` of a line block is written with its backslash: a blank or the start of the content
/// stands before it (C2-I-102).
fn keeps_backslash(nodes: Arr<'_>, at: usize) -> bool {
    let before = (0..at)
        .rev()
        .filter_map(|i| nodes.get(i))
        .find(|n| writes_anything(*n));
    keeps_backslash_behind(before)
}

pub(super) fn writes_anything(node: V<'_>) -> bool {
    !writes_nothing(node) && (kind(node) != NodeKind::Text || !text(node).is_empty())
}

/// [`keeps_backslash`] by the last node that writes anything before the break.
pub(super) fn keeps_backslash_behind(before: Option<V<'_>>) -> bool {
    before.is_none_or(|n| match kind(n) {
        NodeKind::Text => text(n).ends_with([' ', '\t', '\n']),
        NodeKind::SmallCaps => keeps_backslash(children(n), children(n).len()),
        NodeKind::NonBreakingSpace => true,
        NodeKind::Comment => super::inline::is_line_comment(n),
        _ => super::node::is_break(Some(n)),
    })
}

/// Whether `node` is written as one span with a line feed in it.
fn is_broken_span(node: V<'_>) -> bool {
    match kind(node) {
        NodeKind::Code => join_blank_lines(text(node)).contains('\n'),
        NodeKind::Comment => s(node, "form") == Some("braced") && text(node).contains('\n'),
        NodeKind::LiteralInline
        | NodeKind::Math
        | NodeKind::RawInline
        | NodeKind::CriticComment => text(node).contains('\n'),
        _ => false,
    }
}

/// Whether the source of the inline `node` has marks of its own around its content.
pub(super) fn is_marked(node: V<'_>) -> bool {
    !matches!(
        kind(node),
        NodeKind::Text
            | NodeKind::Comment
            | NodeKind::SmallCaps
            | NodeKind::Ruby
            | NodeKind::RubyPair
    )
}

fn writes_nothing(node: V<'_>) -> bool {
    match kind(node) {
        NodeKind::Ruby => super::node::list(node, "pairs").is_none_or(Arr::is_empty),
        NodeKind::CitationGroup => s(node, "raw").is_none_or(str::is_empty),
        _ => super::inline::holds_nothing(node),
    }
}

/// The last characters of `before` and `value` on the line, enough for a blank and a percent sign.
fn tail(before: &str, value: &str) -> String {
    let line_end = |c: &char| *c != '\n';
    let last = value.chars().rev().chain(before.chars().rev());
    let kept: Vec<char> = last.take(3).take_while(line_end).collect();
    let plain = |c: char| {
        if matches!(c, ' ' | '\t' | '%') {
            c
        } else {
            FILLED
        }
    };
    kept.into_iter().rev().map(plain).collect()
}
