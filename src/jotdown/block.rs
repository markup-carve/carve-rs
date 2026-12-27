use crate::jotdown::Alignment;
use crate::jotdown::OrderedListNumbering::AlphaLower;
use crate::jotdown::OrderedListNumbering::AlphaUpper;
use crate::jotdown::OrderedListNumbering::Decimal;
use crate::jotdown::OrderedListNumbering::RomanLower;
use crate::jotdown::OrderedListNumbering::RomanUpper;
use crate::jotdown::OrderedListStyle::Paren;
use crate::jotdown::OrderedListStyle::ParenParen;
use crate::jotdown::OrderedListStyle::Period;

use crate::jotdown::attr;
use crate::jotdown::lex;

use Atom::*;
use Container::*;
use Leaf::*;
use ListType::*;

mod open_divs;
use open_divs::OpenDivs;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event<'s> {
    pub kind: EventKind<'s>,
    pub span: std::ops::Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventKind<'s> {
    Enter(Node<'s>),
    Inline,
    Exit(Node<'s>),
    Atom(Atom),
    Stale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Node<'s> {
    Container(Container<'s>),
    Leaf(Leaf<'s>),
}

/// Open containers past which a block parses as a paragraph, well above the import depth limit.
const MAX_OPEN_CONTAINERS: usize = 1024;

#[must_use]
pub fn parse(src: &str) -> Vec<Event<'_>> {
    TreeParser::new(src).parse()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Block<'s> {
    /// An atomic block, containing no children elements.
    Atom(Atom),
    /// A leaf block, containing only inline elements.
    Leaf(Leaf<'s>),
    /// A container block, containing children blocks.
    Container(Container<'s>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Atom {
    /// A line with no non-whitespace characters.
    Blankline,
    /// A list of attributes.
    Attributes,
    /// carve-rs: a later line of a list of attributes.
    AttributesMore,
    /// A thematic break.
    ThematicBreak,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leaf<'s> {
    Paragraph,
    Heading {
        level: u32,
        has_section: bool,
        pos: u32,
    },
    DescriptionTerm,
    TableCell(Alignment),
    Caption,
    LinkDefinition {
        label: &'s str,
    },
    CodeBlock {
        language: &'s str,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Container<'s> {
    Document,
    Blockquote,
    Div { class: &'s str },
    List { ty: ListType, tight: bool },
    ListItem(ListItemKind),
    Footnote { label: &'s str },
    Table,
    TableRow { head: bool },
    Section { pos: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListItemKind {
    Task { checked: bool },
    Description,
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListType {
    Unordered(u8),
    Ordered(ListNumber, crate::jotdown::OrderedListStyle),
    Task(u8),
    Description,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListNumber {
    pub numbering: crate::jotdown::OrderedListNumbering,
    pub value: u64,
    /// The marker is one letter: only then can a roman marker also read as alphabetic (`ivi.` is
    /// five but not `v`).
    pub single_letter: bool,
}

impl ListNumber {
    /// Return additional value that this number could represent, if any.
    fn ambiguity(self) -> Option<Self> {
        // assume roman if ambiguous (prioritized during parsing)
        match self.numbering {
            RomanLower | RomanUpper if self.single_letter => match self.value {
                1 => Some("i"),
                5 => Some("v"),
                10 => Some("x"),
                50 => Some("l"),
                100 => Some("c"),
                500 => Some("d"),
                1000 => Some("m"),
                _ => None,
            }
            .map(|single_digit| ListNumber {
                numbering: if self.numbering == RomanLower {
                    AlphaLower
                } else {
                    AlphaUpper
                },
                value: AlphaLower.parse_number(single_digit),
                single_letter: true,
            }),
            _ => None,
        }
    }
}

impl ListType {
    /// The other reading of an ambiguous single-letter roman marker, if any.
    fn ambiguity(self) -> Option<Self> {
        match self {
            Ordered(n, s) => n.ambiguity().map(|na| Ordered(na, s)),
            _ => None,
        }
    }

    /// Whether an item of type `other` reads in the same style as this one. Ordered items compare
    /// numbering and delimiter only: djot.js never checks the number.
    fn same_style(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Ordered(ListNumber { numbering: n0, .. }, s0),
                Ordered(ListNumber { numbering: n1, .. }, s1),
            ) => n0 == n1 && s0 == s1,
            _ => self == other,
        }
    }
}

#[derive(Debug)]
struct OpenList {
    /// Type of the list, an initial guess is made but may change if ambiguous. Also used to
    /// determine whether this list should be continued or a new one should be created.
    ty_start: ListType,
    /// The alphabetic reading of an ambiguous first marker (`i.`, `(V)`) while later items have
    /// not ruled it out. djot.js keeps both styles open and lets each item narrow them; a list
    /// still ambiguous at its end is roman (`ty_start`).
    ty_alt: Option<ListType>,
    /// Depth in the tree where the direct list items of the list are. Needed to determine when to
    /// close the list.
    depth: u16,
    /// Index to event in tree, required to update list type and tightness.
    event: usize,
    /// The column of the first item's marker.
    indent: usize,
}

/// The list an item continues. djot.js closes the list, and every item in it, at a line that is
/// neither indented past the first item's marker nor a marker of the list's style (carve#7836).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ListColumn {
    indent: usize,
    ty: ListType,
    alt: Option<ListType>,
}

impl ListColumn {
    fn admits(&self, ty: ListType) -> bool {
        let alt = ty.ambiguity();
        let matches = |t: &ListType| t.same_style(&ty) || alt.is_some_and(|a| t.same_style(&a));
        matches(&self.ty) || self.alt.as_ref().is_some_and(matches)
    }

    /// Whether `line`, measured in the item's lines, keeps the list open.
    fn holds(&self, line: &str, whitespace: usize, next: &Kind) -> bool {
        whitespace > self.indent
            || match next {
                Kind::Atom(Blankline) => true,
                Kind::ListItem { ty, .. } => self.admits(*ty),
                Kind::Atom(ThematicBreak) => matches!(self.ty, ListType::Unordered(m)
                    if line.as_bytes().get(whitespace) == Some(&m)
                        && line.as_bytes().get(whitespace + 1).is_some_and(|c| is_space_byte(*c))),
                _ => false,
            }
    }
}

impl OpenList {
    /// Whether an item of type `ty` continues the list: its readings share a style with the
    /// list's. The list keeps only the shared readings.
    fn narrow(&mut self, ty: ListType) -> bool {
        let alt = ty.ambiguity();
        let matches = |t: &ListType| t.same_style(&ty) || alt.is_some_and(|a| t.same_style(&a));
        let keep_start = matches(&self.ty_start);
        let keep_alt = self.ty_alt.as_ref().is_some_and(matches);
        if !keep_start {
            match self.ty_alt.take() {
                Some(alt) if keep_alt => self.ty_start = alt,
                _ => return false,
            }
        } else if !keep_alt {
            self.ty_alt = None;
        }
        true
    }
}

/// Parser for block-level tree structure of entire document.
struct TreeParser<'s> {
    src: &'s str,
    /// A blank line right in the innermost list or one of its items, not yet followed by a block
    /// there (djot.js `blanklines`).
    prev_blankline: bool,
    prev_loose: bool,
    attr_start: Option<usize>,
    /// Stack of currently open lists.
    open_lists: Vec<OpenList>,
    /// Stack of currently open sections.
    open_sections: Vec<usize>,
    /// Alignments for each column in for the current table.
    alignments: Vec<Alignment>,
    /// Current container depth.
    open: Vec<usize>,
    /// Buffer queue for next events. Events are buffered until no modifications due to future
    /// characters are needed.
    events: Vec<Event<'s>>,
    /// carve-rs: how far right of a container's later lines its first line starts, for the
    /// block that line opens.
    first_line_shift: usize,
}

impl<'s> TreeParser<'s> {
    #[must_use]
    fn new(src: &'s str) -> Self {
        Self {
            src,
            prev_blankline: false,
            prev_loose: false,
            attr_start: None,
            open_lists: Vec::new(),
            alignments: Vec::new(),
            open_sections: Vec::new(),
            open: Vec::new(),
            events: Vec::new(),
            first_line_shift: 0,
        }
    }

    #[must_use]
    fn parse(mut self) -> Vec<Event<'s>> {
        self.enter(Node::Container(Document), 0..0);

        let mut lines = lines(self.src).collect::<Vec<_>>();
        let mut line_pos = 0;
        while line_pos < lines.len() {
            let line_count = self.parse_block(&mut lines[line_pos..], true);
            if line_count == 0 {
                break;
            }
            line_pos += line_count;
        }
        while let Some(l) = self.open_lists.pop() {
            self.close_list(&l, self.src.len());
        }

        for _ in std::mem::take(&mut self.open_sections).drain(..) {
            self.exit(self.src.len()..self.src.len());
        }

        self.exit(self.src.len()..self.src.len()); // Document
        debug_assert!(self.open.is_empty());

        self.events
    }

    fn inline(&mut self, span: std::ops::Range<usize>) {
        self.events.push(Event {
            kind: EventKind::Inline,
            span,
        });
    }

    fn enter(&mut self, node: Node<'s>, span: std::ops::Range<usize>) -> usize {
        let i = self.events.len();
        self.open.push(i);
        self.events.push(Event {
            kind: EventKind::Enter(node),
            span,
        });
        i
    }

    fn exit(&mut self, span: std::ops::Range<usize>) -> usize {
        let i = self.events.len();
        let EventKind::Enter(node) = self.events[self.open.pop().unwrap()].kind else {
            panic!();
        };
        self.events.push(Event {
            kind: EventKind::Exit(node),
            span,
        });
        i
    }

    /// Recursively parse a block and all of its children. Return number of lines the block uses.
    fn parse_block(&mut self, lines: &mut [std::ops::Range<usize>], top_level: bool) -> usize {
        let open_list = self
            .open_lists
            .last()
            .filter(|list| usize::from(list.depth) == self.open.len())
            .map(|list| ListColumn {
                indent: list.indent,
                ty: list.ty_start,
                alt: list.ty_alt,
            });
        let list_marker = open_list.and_then(|list| match list.ty {
            ListType::Unordered(marker) => Some(marker),
            _ => None,
        });
        if let Some(MeteredBlock {
            mut kind,
            span: mut span_start,
            mut line_count,
            mut raw_line,
        }) = MeteredBlock::new(
            lines.iter().map(|sp| &self.src[sp.clone()]),
            list_marker,
            open_list,
            std::mem::take(&mut self.first_line_shift),
        )
        {
            // carve-rs: a later line of an attribute block stands right of its brace in the source,
            // which inside a list item the stripped lines do not show (djot.js).
            if matches!(kind, Kind::AttributeLines { .. }) {
                let brace = column(self.src, span_start.start + lines[0].start);
                let outside = lines[1..line_count].iter().position(|l| {
                    let at = l.start + self.src[l.clone()].len()
                        - self.src[l.clone()].trim_start_matches([' ', '\t']).len();
                    column(self.src, at) <= brace
                });
                if let Some(at) = outside {
                    kind = Kind::Paragraph;
                    span_start = span_start.start..span_start.start;
                    raw_line = Some(at + 1);
                    line_count = Kind::paragraph_after(
                        lines[1..].iter().map(|l| &self.src[l.clone()]),
                        at + 1,
                    );
                }
            }
            // carve-rs: a container past the nesting cap reads as paragraph text, which bounds
            // the recursion; the importer refuses that depth anyway (C2-A-171).
            if self.open.len() >= MAX_OPEN_CONTAINERS
                && matches!(
                    kind,
                    Kind::Blockquote { .. }
                        | Kind::ListItem { .. }
                        | Kind::Definition { footnote: true, .. }
                        | Kind::Fenced {
                            kind: FenceKind::Div,
                            ..
                        }
                )
            {
                kind = Kind::Paragraph;
                span_start = span_start.start..span_start.start;
                raw_line = None;
                line_count =
                    Kind::paragraph_after(lines[1..].iter().map(|l| &self.src[l.clone()]), 0);
            }
            let lines = &mut lines[..line_count];
            if let Some(at) = raw_line {
                lines[at].start = self.src[..lines[at].start].rfind('\n').map_or(0, |n| n + 1);
            }
            let span_start = (span_start.start + lines[0].start)..(span_start.end + lines[0].start);

            // ignore trailing blanklines after tables if any
            let (lines, line_count) = if matches!(
                kind,
                Kind::Table {
                    caption: false,
                    blankline: true,
                }
            ) {
                let lc = line_count
                    - lines
                        .iter()
                        .rev()
                        .take_while(|l| {
                            self.src[(*l).clone()]
                                .trim_matches(is_space)
                                .is_empty()
                        })
                        .count();
                (&mut lines[..lc], lc)
            } else {
                (lines, line_count)
            };

            let end_line = lines[lines.len() - 1].clone();
            let span_end = match kind {
                Kind::Fenced {
                    has_closing_fence: true,
                    ..
                } => end_line,
                _ => end_line.end..end_line.end,
            };

            // part of first inline that is from the outer block
            let outer_len = span_start.end - lines[0].start;

            // skip outer block part for inner content
            lines[0].start += outer_len;
            match kind {
                Kind::Blockquote { .. }
                    if lines[0].start < lines[0].end
                        && matches!(self.src.as_bytes()[lines[0].start], b'\t' | b' ') =>
                {
                    lines[0].start += 1;
                }
                Kind::Heading { level, .. } => {
                    for line in lines.iter_mut().skip(1) {
                        let l = &self.src.as_bytes()[line.clone()];
                        let l = &l[l.iter().take_while(|c| is_space_byte(**c)).count()..];
                        let hash = l.iter().take_while(|c| **c == b'#').count();
                        let l = &l[hash..];
                        let post_ws = l.iter().take_while(|c| is_space_byte(**c)).count();
                        let l = &l[post_ws..];
                        if post_ws > 0 {
                            debug_assert_eq!(level, hash);
                            line.start += line.len() - l.len();
                        }
                    }
                }
                _ => {}
            }

            // skip opening and closing fence of code block / div
            let lines = if let Kind::Fenced {
                has_closing_fence, ..
            } = kind
            {
                let l = lines.len() - usize::from(has_closing_fence);
                &mut lines[1..l]
            } else {
                lines
            };

            // close list if a non list item or a list item of new type appeared
            if let Some(list) = self.open_lists.last_mut() {
                debug_assert!(usize::from(list.depth) <= self.open.len());
                if self.open.len() == usize::from(list.depth) {
                    let continues = match kind {
                        Kind::ListItem { ty, .. } => list.narrow(ty),
                        _ => false,
                    };
                    if !continues {
                        let l = self.open_lists.pop().unwrap();
                        self.prev_blankline = false;
                        self.close_list(&l, span_start.start);
                    }
                }
            }

            // djot.js: an item that opens with a list clears the blank lines before it (carve#7815).
            let in_list = self
                .open_lists
                .last()
                .is_some_and(|l| self.open.len() <= usize::from(l.depth) + 1);
            let item_opens_nested_list = matches!(kind, Kind::ListItem { .. })
                && matches!(
                    IdentifiedBlock::new(&self.src[lines[0].clone()]).kind,
                    Kind::ListItem { .. }
                );
            if matches!(kind, Kind::Atom(Atom::Blankline)) {
                self.prev_blankline |= in_list;
            } else {
                self.prev_loose = false;
                if self.prev_blankline {
                    if let Some(&OpenList { event, depth, .. }) = self.open_lists.last() {
                        let at_item = usize::from(depth) >= self.open.len();
                        if (at_item && !item_opens_nested_list)
                            || (in_list && !matches!(kind, Kind::ListItem { .. }))
                        {
                            if let EventKind::Enter(Node::Container(List { tight, .. })) =
                                &mut self.events[event].kind
                            {
                                if *tight {
                                    // carve-rs: only a block outside the item may still end the list, so
                                    // only then is the blank line kept out of it when the list closes.
                                    self.prev_loose =
                                        at_item && !matches!(kind, Kind::ListItem { .. });
                                    *tight = false;
                                }
                            }
                        }
                    }
                }
                self.prev_blankline = false;
            }

            let block = match kind {
                Kind::Atom(a) => Block::Atom(a),
                Kind::AttributeLines { .. } => Block::Atom(Attributes),
                Kind::Paragraph => Block::Leaf(Paragraph),
                Kind::Heading { level } => Block::Leaf(Heading {
                    level: u32::try_from(level).unwrap_or(u32::MAX),
                    has_section: top_level,
                    pos: span_start.start as u32,
                }),
                Kind::Fenced {
                    kind: FenceKind::CodeBlock(..),
                    spec,
                    ..
                } => Block::Leaf(CodeBlock { language: spec }),
                Kind::Fenced {
                    kind: FenceKind::Div,
                    spec,
                    ..
                } => Block::Container(Div { class: spec }),
                Kind::Definition {
                    footnote: false,
                    label,
                    ..
                } => Block::Leaf(LinkDefinition { label }),
                Kind::Definition {
                    footnote: true,
                    label,
                    ..
                } => Block::Container(Footnote { label }),
                Kind::Blockquote { .. } => Block::Container(Blockquote),
                Kind::ListItem { ty, .. } => Block::Container(ListItem(match ty {
                    ListType::Task(..) => ListItemKind::Task {
                        checked: self.src.as_bytes()[span_start.start + 3] != b' ',
                    },
                    ListType::Description => ListItemKind::Description,
                    _ => ListItemKind::List,
                })),
                Kind::Table { .. } => Block::Container(Table),
            };

            match block {
                // carve-rs: each later line of an attribute block is its own event.
                Block::Atom(a) if matches!(kind, Kind::AttributeLines { .. }) => {
                    self.attr_start = self.attr_start.or(Some(self.events.len()));
                    self.events.push(Event {
                        kind: EventKind::Atom(a),
                        span: span_start.start..lines[0].end,
                    });
                    for line in &lines[1..] {
                        self.events.push(Event {
                            kind: EventKind::Atom(AttributesMore),
                            span: line.clone(),
                        });
                    }
                }
                Block::Atom(a) => self.events.push(Event {
                    kind: EventKind::Atom(a),
                    span: span_start,
                }),
                Block::Leaf(l) => self.parse_leaf(l, &kind, span_start, span_end, lines),
                Block::Container(Table) => self.parse_table(lines, span_start, span_end),
                Block::Container(c) => {
                    self.parse_container(c, &kind, span_start, span_end, outer_len, lines);
                }
            }

            if matches!(kind, Kind::Atom(Attributes) | Kind::AttributeLines { .. }) {
                self.attr_start = self.attr_start.or_else(|| Some(self.events.len() - 1));
            } else {
                self.attr_start = None;
            }

            line_count
        } else {
            0
        }
    }

    fn parse_leaf(
        &mut self,
        leaf: Leaf<'s>,
        k: &Kind,
        span_start: std::ops::Range<usize>,
        span_end: std::ops::Range<usize>,
        mut lines: &mut [std::ops::Range<usize>],
    ) {
        if let Kind::Fenced { spec, .. } = k {
            let fence = utf16_column(self.src, span_start.start);
            for line in lines.iter_mut() {
                let indent_line = self.src.as_bytes()[line.clone()]
                    .iter()
                    .take_while(|c| **c != b'\n' && is_space_byte(**c))
                    .count();
                // djot.js keeps code text from the fence's column, or from the first character
                // left of it, measured on the source line: it takes back a `>` there too. A later
                // line's prefix is ASCII, so its bytes are columns.
                let at = column(self.src, line.start);
                let first = at + indent_line;
                line.start = line.start - at + fence.min(first);
            }

            // trim ending whitespace of raw block
            if spec.starts_with('=') {
                if let Some(last) = lines.len().checked_sub(1) {
                    lines[last] = self.trim_end(lines[last].clone());
                }
            }
        } else {
            // trim starting whitespace of each inline
            for line in lines.iter_mut() {
                *line = self.trim_start(line.clone());
            }

            // skip first inline if empty
            if lines.first().is_some_and(std::ops::Range::is_empty) {
                lines = &mut lines[1..];
            }

            if matches!(leaf, LinkDefinition { .. }) {
                // trim ending whitespace of each inline
                for line in lines.iter_mut() {
                    *line = self.trim_end(line.clone());
                }
            }

            // trim ending whitespace of block
            let l = lines.len();
            if l > 0 {
                let line = lines[l - 1].clone();
                lines[l - 1] = self.keep_final_break(&leaf, self.trim_end(line.clone()), line.end);
            }
        }

        if let Kind::Heading { level, .. } = k {
            // open and close sections
            if let Leaf::Heading {
                has_section: true, ..
            } = leaf
            {
                let first_close = self
                    .open_sections
                    .iter()
                    .rposition(|l| l < level)
                    .map_or(0, |i| i + 1);
                let pos = span_start.start as u32;
                for i in 0..(self.open_sections.len() - first_close) {
                    let EventKind::Enter(node) = self.events[self.open.pop().unwrap()].kind else {
                        panic!();
                    };
                    let end = self
                        .attr_start
                        .map_or(span_start.start, |a| self.events[a].span.start);
                    self.events.insert(
                        self.attr_start.map_or(self.events.len(), |a| a + i),
                        Event {
                            kind: EventKind::Exit(node),
                            span: end..end,
                        },
                    );
                }
                self.open_sections.drain(first_close..);
                self.open_sections.push(*level);
                self.enter(
                    Node::Container(Section { pos }),
                    span_start.start..span_start.start,
                );
            }
        }

        self.enter(Node::Leaf(leaf), span_start);
        lines
            .iter()
            .filter(|l| !l.is_empty())
            .for_each(|line| self.inline(line.clone()));
        self.exit(span_end);
    }

    fn parse_container(
        &mut self,
        c: Container<'s>,
        k: &Kind,
        mut span_start: std::ops::Range<usize>,
        span_end: std::ops::Range<usize>,
        outer_len: usize,
        lines: &mut [std::ops::Range<usize>],
    ) {
        // carve-rs: djot.js measures a marker's width in UTF-16 units, not bytes (a note label).
        let marker = self
            .src
            .get(span_start.end.saturating_sub(outer_len)..span_start.end)
            .unwrap_or_default();
        let outer_width = if marker.is_ascii() {
            outer_len
        } else {
            marker.encode_utf16().count()
        };
        let quote_column = column(self.src, span_start.start);
        let first_is_text = lines.first().is_some_and(|first| {
            matches!(
                IdentifiedBlock::new(&self.src[first.clone()]).kind,
                Kind::Paragraph | Kind::Atom(Blankline)
            )
        });
        let task_opens_fence = lines
            .first()
            .is_some_and(|line| code_fence_line(&self.src[line.clone()]).is_some());
        // djot.js measures every line from the same column, but a task's later lines strip less
        // than its box: blocks its first line opens, at any depth, sit that much further right.
        let first_line_shift = match k {
            Kind::ListItem { ty: Task(..), indent, col, code_fence: None, .. } if !task_opens_fence => {
                col - indent + outer_width.saturating_sub(indent + 2)
            }
            Kind::ListItem { indent, col, .. } => col - indent,
            _ => 0,
        };
        // carve#7508: djot.js measures what a task's first line opens from its column there, so a
        // heading up to the last marker on that line leaves it.
        let first_line = lines.first().cloned().unwrap_or_default();
        let last_marker = std::cell::LazyCell::new(|| {
            let shift = if let Kind::ListItem { indent, col, .. } = k { col - indent } else { 0 };
            let start = shift + outer_len + first_line.start.saturating_sub(span_start.end);
            last_marker_offset(&self.src[first_line.clone()]).map(|at| start + at)
        });
        // update spans, remove indentation / container prefix
        let mut wrapped_attribute_indent = None;
        let mut nested_note_indent = None;
        let mut fence_cap = FenceCap::new(lines.first().map(|first| {
            let text = &self.src[first.clone()];
            let lead = text.len() - text.trim_start_matches(is_space).len();
            let indent = if let Kind::ListItem { indent, .. } = k { *indent } else { 0 };
            let column = indent + outer_len + (first.start + lead).saturating_sub(span_start.end);
            (text, column)
        }));
        lines.iter_mut().enumerate().skip(1).for_each(|(index, sp)| {
            let src = &self.src[sp.clone()];
            let src_t = src.trim_matches(is_space);
            // A blank line trims to an empty slice at its start, so measure from the left.
            let whitespace = src.len() - src.trim_start_matches(is_space).len();
            let attribute_indent = wrapped_attribute_indent;
            if matches!(k, Kind::Definition { footnote: true, .. }) {
                if nested_note_indent.is_some_and(|cap| whitespace <= cap)
                    && !src_t.trim_matches(is_space).is_empty()
                {
                    nested_note_indent = None;
                }
                if whitespace < outer_width
                    && matches!(IdentifiedBlock::new(src).kind, Kind::Definition { footnote: true, .. })
                {
                    nested_note_indent = Some(whitespace);
                }
            }
            let skip = match k {
                Kind::Blockquote { literal, .. } => {
                    if literal.contains(&index) {
                        0
                    } else if src_t == ">" {
                        // The space after the marker is part of the prefix on a blank quote line too.
                        whitespace + 1 + usize::from(src[whitespace + 1..].starts_with([' ', '\t']))
                    } else if src_t.starts_with('>')
                        && src_t[1..].starts_with(is_space)
                    {
                        // carve-rs: djot.js keeps absolute columns, so the content of a shifted `>`
                        // starts at the first line's content column, as far as spaces allow.
                        let spaces =
                            src_t[1..].len() - src_t[1..].trim_start_matches([' ', '\t']).len();
                        (quote_column + 2)
                            .saturating_sub(column(self.src, sp.start))
                            .clamp(whitespace + 1, whitespace + 1 + spaces)
                    } else {
                        0
                    }
                }
                // A fence inside a task uses the whole task marker as its
                // container prefix. Keeping the box's columns here turns
                // marker padding into literal raw/code payload.
                Kind::ListItem { ty: Task(..), code_fence, .. }
                    if code_fence.is_some() || task_opens_fence =>
                {
                    whitespace.min(attribute_indent.unwrap_or(outer_width))
                }
                Kind::ListItem { ty: Task(..), .. }
                    if matches!(IdentifiedBlock::new(src).kind, Kind::Heading { .. })
                        && last_marker.is_some_and(|column| whitespace <= column) =>
                {
                    whitespace.min(outer_width)
                }
                Kind::ListItem { ty: Task(..), indent, .. } => {
                    whitespace.min(indent.saturating_add(2))
                }
                Kind::ListItem { .. }
                    if whitespace <= outer_width
                        && matches!(IdentifiedBlock::new(src).kind, Kind::Atom(Attributes)) =>
                {
                    0
                }
                Kind::ListItem { .. } => whitespace.min(outer_width),
                // carve-rs: djot.js compares absolute columns. Blocks opened after the marker
                // sit at its width; otherwise a note strips the same amount from every line it
                // continues, keeping later nested blocks in their order.
                Kind::Definition { indent, .. } if first_is_text => whitespace.min(indent + 1),
                Kind::Definition { .. } => whitespace.min(nested_note_indent.unwrap_or(outer_width)),
                Kind::Fenced { indent, .. } => whitespace.min(*indent),
                _ => panic!("non-container {k:?}"),
            };
            let skip = if matches!(k, Kind::ListItem { .. }) {
                skip.min(fence_cap.step(src, whitespace, outer_width))
            } else {
                skip
            };
            let len = self.src.as_bytes()[sp.clone()]
                .iter()
                .take_while(|c| **c != b'\n')
                .count();
            sp.start += skip.min(len);
            if task_opens_fence {
                if matches!(IdentifiedBlock::new(src).kind, Kind::AttributeLines { .. }) {
                    wrapped_attribute_indent = Some(whitespace);
                } else if src_t.contains('}') {
                    wrapped_attribute_indent = None;
                }
            }
        });

        if let Kind::ListItem { ty, indent, .. } = k {
            let same_depth = self
                .open_lists
                .last()
                .is_none_or(|OpenList { depth, .. }| usize::from(*depth) < self.open.len());
            if same_depth {
                let tight = true;
                let event = self.enter(
                    Node::Container(Container::List { ty: *ty, tight }),
                    span_start.start..span_start.start,
                );
                self.open_lists.push(OpenList {
                    ty_start: *ty,
                    ty_alt: ty.ambiguity(),
                    depth: self.open.len().try_into().unwrap(),
                    event,
                    indent: *indent,
                });
            }
        }

        let dt = if let ListItem(ListItemKind::Description) = c {
            let dt = self.enter(Node::Leaf(DescriptionTerm), span_start.clone());
            let start = self.trim_end(span_start.clone()).end;
            self.exit(start..start);
            span_start = lines[0].start..lines[0].start;
            Some((dt, self.events.len(), self.open.len()))
        } else {
            None
        };

        self.enter(Node::Container(c), span_start);
        // The newline on an empty marker line is not a blank line in its item.
        let mut l = usize::from(
            matches!(k, Kind::ListItem { .. })
                && lines
                    .first()
                    .is_some_and(|line| self.src[line.clone()].trim_matches(is_space).is_empty()),
        );
        self.first_line_shift = if l == 0 { first_line_shift } else { 0 };
        while l < lines.len() {
            l += self.parse_block(&mut lines[l..], false);
        }

        if let Some((empty_term, enter_detail, open_detail)) = dt {
            let enter_term = enter_detail + 1;
            // djot.js 0.3.2 promotes the first child paragraph; blank lines are no children and the
            // paragraph's block attributes do not reach the term (carve-rs#5305).
            // Note and link definitions leave the item in djot.js, so they are no children either.
            let term_at = term_candidate(&self.events, enter_term);
            if let Some(term_at) = term_at {
                if let EventKind::Enter(Node::Leaf(l @ Paragraph)) = &mut self.events[term_at].kind {
                    // convert paragraph into description term
                    *l = DescriptionTerm;
                    let mut depth = 0usize;
                    for e in &mut self.events[enter_term..term_at] {
                        match e.kind {
                            EventKind::Enter(_) => depth += 1,
                            EventKind::Exit(_) => depth = depth.saturating_sub(1),
                            EventKind::Atom(Attributes | AttributesMore) if depth == 0 => {
                                e.kind = EventKind::Stale;
                            }
                            _ => {}
                        }
                    }
                    let Some(inner) = self.events[term_at + 1..]
                        .iter_mut()
                        .position(|e| matches!(e.kind, EventKind::Exit(Node::Leaf(Paragraph))))
                    else {
                        panic!()
                    };
                    let exit_term = term_at + 1 + inner;
                    if let EventKind::Exit(Node::Leaf(l)) = &mut self.events[exit_term].kind {
                        *l = DescriptionTerm;
                    } else {
                        panic!()
                    }

                    // remove empty description term
                    self.events[empty_term].kind = EventKind::Stale;
                    self.events[empty_term + 1].kind = EventKind::Stale;

                    // move out term before detail
                    self.events[term_at].span = self.events[empty_term].span.clone();
                    let first_detail = self.events[exit_term + 1..]
                        .iter()
                        .position(|e| !matches!(e.kind, EventKind::Atom(Blankline)))
                        .map_or(self.events.len(), |i| exit_term + 1 + i);
                    let detail_pos = self
                        .events
                        .get(first_detail)
                        .map_or_else(|| self.events.last().unwrap().span.end, |e| e.span.start);
                    for (i, j) in (enter_term..first_detail).enumerate() {
                        self.events[enter_detail + i] = self.events[j].clone();
                    }
                    self.events[first_detail - 1] = Event {
                        kind: EventKind::Enter(Node::Container(c)),
                        span: detail_pos..detail_pos,
                    };
                    self.open[open_detail] = first_detail - 1;
                }
            }
        }

        if let Some(OpenList { depth, .. }) = self.open_lists.last() {
            debug_assert!(usize::from(*depth) <= self.open.len());
            if self.open.len() == usize::from(*depth) {
                self.prev_blankline = false;
                self.prev_loose = false;
                let l = self.open_lists.pop().unwrap();
                self.close_list(&l, span_end.start);
            }
        }

        // djot.js reads the line end after a closing div fence as a blank line; in a list
        // item it loosens the list that continues after it (CC-2802).
        let fence_closed = matches!(
            k,
            Kind::Fenced {
                kind: FenceKind::Div,
                ..
            }
        ) && !span_end.is_empty();
        self.exit(span_end);
        if fence_closed
            && self.open.last().is_some_and(|&at| {
                matches!(
                    self.events[at].kind,
                    EventKind::Enter(Node::Container(ListItem(..)))
                )
            })
        {
            self.prev_blankline = true;
        }
    }

    fn parse_table(
        &mut self,
        lines: &mut [std::ops::Range<usize>],
        span_start: std::ops::Range<usize>,
        span_end: std::ops::Range<usize>,
    ) {
        self.alignments.clear();
        self.enter(Node::Container(Table), span_start.clone());

        let caption_line = lines
            .iter()
            .position(|sp| {
                self.src[sp.clone()]
                    .trim_start_matches(is_space)
                    .starts_with('^')
            })
            .map_or(lines.len(), |caption_line| {
                self.enter(Node::Leaf(Caption), span_start.clone());
                lines[caption_line] = self.trim_start(lines[caption_line].clone());
                lines[caption_line].start += 2;
                lines[lines.len() - 1] = self.trim_end(lines[lines.len() - 1].clone());
                for line in &lines[caption_line..] {
                    self.inline(line.clone());
                }
                self.exit(span_end.clone());
                caption_line
            });

        let mut last_row_event = None;
        for row in &lines[..caption_line] {
            let row = self.trim(row.clone());
            if table_comment(&self.src[row.clone()]) {
                continue;
            }
            if row.is_empty() {
                break;
            }
            let row_event_enter = self.enter(
                Node::Container(TableRow { head: false }),
                row.start..(row.start + 1),
            );
            let (pipes, verbatim) = row_pipes(&self.src[row.clone()]);
            let mut cell_start = row.start + 1;
            let mut separator_row = true;
            let mut column_index = 0;
            for pos in pipes.into_iter().map(|p| row.start + p) {
                let span = self.trim(cell_start..pos);
                let cell = &self.src[span.clone()];
                let separator_cell = match cell.len() {
                    0 => false,
                    1 => cell == "-",
                    2 => matches!(cell, ":-" | "--" | "-:"),
                    l => {
                        matches!(cell.as_bytes()[0], b'-' | b':')
                            && matches!(cell.as_bytes()[l - 1], b'-' | b':')
                            && cell.bytes().skip(1).take(l - 2).all(|c| c == b'-')
                    }
                };
                // djot.js reads a separator only from the byte after the opening `|`.
                let padded_first = column_index == 0 && span.start != cell_start;
                separator_row &= separator_cell && !padded_first;
                self.enter(
                    Node::Leaf(TableCell(
                        self.alignments
                            .get(column_index)
                            .copied()
                            .unwrap_or(Alignment::Unspecified),
                    )),
                    cell_start..cell_start,
                );
                self.inline(span);
                self.exit(pos..(pos + 1));
                cell_start = pos + 1;
                column_index += 1;
            }

            if separator_row && !verbatim {
                self.alignments.clear();
                self.alignments.extend(
                    self.events[row_event_enter + 1..]
                        .iter()
                        .filter(|e| matches!(e.kind, EventKind::Inline))
                        .map(|e| {
                            let cell = &self.src[e.span.clone()];
                            let l = cell.as_bytes()[0] == b':';
                            let r = cell.as_bytes()[cell.len() - 1] == b':';
                            match (l, r) {
                                (false, false) => Alignment::Unspecified,
                                (false, true) => Alignment::Right,
                                (true, false) => Alignment::Left,
                                (true, true) => Alignment::Center,
                            }
                        }),
                );
                self.open.pop();
                self.events.drain(row_event_enter..); // remove table row
                if let Some((head_row_enter, head_row_exit)) = last_row_event {
                    self.events[head_row_enter + 1..]
                        .iter_mut()
                        .filter(|e| {
                            matches!(
                                e.kind,
                                EventKind::Enter(Node::Leaf(TableCell(..)))
                                    | EventKind::Exit(Node::Leaf(TableCell(..)))
                            )
                        })
                        .zip(
                            self.alignments
                                .iter()
                                .copied()
                                .chain(std::iter::repeat(Alignment::Unspecified))
                                .flat_map(|a| [a, a].into_iter()),
                        )
                        .for_each(|(e, new_align)| match &mut e.kind {
                            EventKind::Enter(Node::Leaf(TableCell(alignment)))
                            | EventKind::Exit(Node::Leaf(TableCell(alignment))) => {
                                *alignment = new_align;
                            }
                            _ => panic!(),
                        });
                    let event: &mut Event = &mut self.events[head_row_enter];
                    if let EventKind::Enter(Node::Container(TableRow { head })) = &mut event.kind {
                        *head = true;
                    } else {
                        panic!()
                    }
                    let event: &mut Event = &mut self.events[head_row_exit];
                    if let EventKind::Exit(Node::Container(TableRow { head })) = &mut event.kind {
                        *head = true;
                    } else {
                        panic!()
                    }
                }
            } else {
                let row_event_exit = self.exit(row.end..row.end); // table row
                last_row_event = Some((row_event_enter, row_event_exit));
            }
        }

        self.exit(span_end);
    }

    fn close_list(&mut self, list: &OpenList, pos: usize) {
        if let EventKind::Enter(Node::Container(List { ty, tight })) =
            &mut self.events[list.event].kind
        {
            if self.prev_loose {
                // ignore blankline at end
                *tight = true;
            }
            *ty = list.ty_start;
        } else {
            panic!()
        }

        self.exit(pos..pos); // list
    }

    fn trim_start(&self, sp: std::ops::Range<usize>) -> std::ops::Range<usize> {
        let s = self.src[sp].trim_start_matches(is_space);
        (s.as_ptr() as usize - self.src.as_ptr() as usize)
            ..(s.as_ptr() as usize + s.len() - self.src.as_ptr() as usize)
    }

    fn trim_end(&self, sp: std::ops::Range<usize>) -> std::ops::Range<usize> {
        let s = self.src[sp].trim_end_matches(is_space);
        (s.as_ptr() as usize - self.src.as_ptr() as usize)
            ..(s.as_ptr() as usize + s.len() - self.src.as_ptr() as usize)
    }

    fn trim(&self, sp: std::ops::Range<usize>) -> std::ops::Range<usize> {
        self.trim_end(self.trim_start(sp))
    }

    /// carve-rs: a block-final backslash is a hard break in djot.js, so keep the line end it escapes.
    fn keep_final_break(
        &self,
        leaf: &Leaf,
        sp: std::ops::Range<usize>,
        end: usize,
    ) -> std::ops::Range<usize> {
        let bytes = &self.src.as_bytes()[sp.clone()];
        let slashes = bytes.iter().rev().take_while(|&&b| b == b'\\').count();
        if matches!(leaf, LinkDefinition { .. }) || slashes % 2 == 0 || sp.end >= end {
            return sp;
        }
        let rest = &self.src.as_bytes()[sp.end..end];
        let newline = rest.iter().position(|&b| b == b'\n');
        sp.start..newline.map_or(end, |n| sp.end + n + 1)
    }
}

/// Parser for a single block.
struct MeteredBlock<'s> {
    kind: Kind<'s>,
    span: std::ops::Range<usize>,
    line_count: usize,
    /// The line an attribute block refused, which its paragraph reads from the source line start.
    raw_line: Option<usize>,
}

impl<'s> MeteredBlock<'s> {
    /// Identify and measure the line length of a single block.
    fn new<I: Iterator<Item = &'s str> + Clone>(
        mut lines: I,
        list_marker: Option<u8>,
        open_list: Option<ListColumn>,
        shift: usize,
    ) -> Option<Self> {
        lines.next().map(|l| {
            let IdentifiedBlock { mut kind, mut span } = IdentifiedBlock::new(l);
            if let Some(marker) = list_marker
                && matches!(kind, Kind::Atom(ThematicBreak))
                && l.as_bytes().get(span.start) == Some(&marker)
                && l.as_bytes().get(span.start + 1).is_some_and(|c| is_space_byte(*c))
            {
                kind = Kind::ListItem {
                    indent: span.start,
                    col: 0,
                    ty: ListType::Unordered(marker),
                    last_blankline: false,
                    lazy: Lazy::default(),
                    code_fence: None,
                    list: None,
                };
                span.end = span.start + 1;
            }
            let base = if matches!(kind, Kind::Blockquote { .. }) { 0 } else { span.end.min(l.len()) };
            let list_item = matches!(kind, Kind::ListItem { .. });
            if let Kind::Blockquote { lazy, .. }
            | Kind::ListItem { lazy, .. }
            | Kind::Definition { lazy, .. } = &mut kind
            {
                lazy.step_at(&l[span.end.min(l.len())..], base);
                if list_item {
                    lazy.content_col = base + 1;
                }
            }
            if let Kind::ListItem { col, code_fence, ty, list, .. } = &mut kind {
                *col = span.start + shift;
                *code_fence = code_fence_opener(&l[span.end.min(l.len())..]);
                *list = open_list.filter(|o| o.admits(*ty));
            }
            if let Kind::Fenced { indent, .. } = &mut kind {
                *indent += shift;
            }
            let rest = lines.clone();
            let mut line_count = 1 + lines.take_while(|l| kind.continues(l)).count();
            let mut raw_line = None;
            // carve-rs: an attribute block that does not end in `}` and a line end is a paragraph.
            if let Kind::AttributeLines {
                state, dangling, ..
            } = kind
            {
                let next_line = rest.clone().nth(line_count - 1).is_some();
                // djot.js closes a block still open after a failure as attributes of nothing.
                if state != attr::State::Done && !(dangling && !next_line) {
                    kind = Kind::Paragraph;
                    span = span.start..span.start;
                    // djot.js rereads a line the block refused (not one it failed on) from its start.
                    if (state != attr::State::Invalid || dangling) && next_line {
                        raw_line = Some(line_count);
                        line_count = Kind::paragraph_after(rest, line_count);
                    } else {
                        line_count = 1 + rest.take_while(|l| kind.continues(l)).count();
                    }
                }
            }
            Self {
                kind,
                span,
                line_count,
                raw_line,
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FenceKind {
    Div,
    CodeBlock(u8),
}

#[cfg_attr(test, derive(PartialEq, Eq))]
#[derive(Debug)]
enum Kind<'s> {
    Atom(Atom),
    Paragraph,
    Heading {
        level: usize,
    },
    Fenced {
        indent: usize,
        fence_length: usize,
        kind: FenceKind,
        spec: &'s str,
        has_closing_fence: bool,
        nested_raw: Option<(u8, usize, bool)>,
    },
    Definition {
        indent: usize,
        footnote: bool,
        label: &'s str,
        last_blankline: bool,
        lazy: Lazy,
    },
    Blockquote {
        lazy: Lazy,
        marker_col: usize,
        /// Indented quote-looking lines reparsed as literal content of a rejected attribute.
        literal: Vec<usize>,
        lines_seen: usize,
    },
    ListItem {
        indent: usize,
        /// carve-rs: the column of the marker in the item's later lines, which a task's first line
        /// places right of where they start; a later line stays in the item only right of it.
        col: usize,
        ty: ListType,
        last_blankline: bool,
        lazy: Lazy,
        code_fence: Option<(u8, usize)>,
        /// The open list this item continues, if any.
        list: Option<ListColumn>,
    },
    Table {
        caption: bool,
        blankline: bool,
    },
    /// carve-rs: an attribute block over more than one line.
    AttributeLines {
        indent: usize,
        state: attr::State,
        /// djot.js failed before the line end and keeps the block open until a line refuses it.
        dangling: bool,
    },
}

/// carve-rs: what the last line of a container leaves open. djot.js continues a container
/// lazily only into an open paragraph, so a line after an attribute block that starts the
/// container's content, or follows a blank line, is not lazy.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Lazy {
    /// The markers before the open paragraph, if one is open, which of them are quotes, and the
    /// column of the innermost one.
    para: Option<(u8, u64, usize)>,
    heading: bool,
    content_col: usize,
    attributes: bool,
    /// An attribute block still unfinished at the end of the line.
    unfinished_attributes: bool,
    /// A code fence a line opened; its lines are no paragraph text.
    fence: Option<LazyFence>,
    /// The containers a closed fence leaves open, which the next line goes on in by their markers.
    open: Option<Path>,
    /// The divs still open; a line that closes one closes the paragraph in it too.
    divs: Option<Box<OpenDivs>>,
    /// The containers and the column of a link definition, whose later lines hold its destination.
    definition: Option<Box<(Path, usize)>>,
}

impl Lazy {
    /// Nested markers read on one line; a cap keeps a line of many markers linear.
    const DEPTH: u8 = 16;

    fn step(&mut self, content: &str) {
        self.step_at(content, 0);
    }

    /// A quote marker keeps an open fence in the quote even when the code
    /// line is left of a nested list item's content column.
    fn step_quoted(&mut self, content: &str, shifted: bool) {
        let held = self.fence.and_then(|fence| {
            let (level, at) = fence.path.walk(content, 0);
            (shifted && fence.path.prefix(level).quotes == fence.path.quotes)
                .then_some((fence, at))
        });
        if let Some((fence, at)) = held {
            self.para = None;
            self.heading = false;
            self.open = None;
            if fence.closed_by(&content[at..]) {
                self.fence = None;
                self.open = Some(fence.path);
            }
        } else {
            self.step(content);
        }
    }

    /// `base` is the column of `content` in the line the container measures.
    fn step_at(&mut self, mut content: &str, base: usize) {
        let len = content.len();
        if self.closes_div(content, base) || self.goes_on_in_definition(content, base) {
            return;
        }
        let Some((path, at)) = self.resume(content, base) else {
            return;
        };
        let Path {
            mut depth,
            mut quotes,
            mut cols,
        } = path;
        let mut col = path.col();
        content = &content[at..];
        let kind = loop {
            if self.reached(depth, quotes, base + len - content.len(), content) {
                // A Djot paragraph is never interrupted: the rest of the line is its text.
                self.attributes = false;
                self.unfinished_attributes = false;
                return;
            }
            let block = IdentifiedBlock::new(content);
            match block.kind {
                Kind::Blockquote { .. }
                | Kind::ListItem { .. }
                | Kind::Definition { footnote: true, .. }
                    if depth < Self::DEPTH && block.span.end <= content.len() =>
                {
                    if matches!(block.kind, Kind::Blockquote { .. }) {
                        quotes |= 1 << depth;
                    }
                    col = base + len - content.trim_start_matches([' ', '\t']).len();
                    cols[usize::from(depth)] = col;
                    content = &content[block.span.end..];
                    depth += 1;
                }
                kind => break kind,
            }
        };
        // djot.js has no lazy line for an unfinished attribute block either.
        self.unfinished_attributes = matches!(kind, Kind::AttributeLines { .. });
        self.attributes = matches!(kind, Kind::Atom(Attributes)) || self.unfinished_attributes;
        self.para = matches!(kind, Kind::Paragraph).then_some((depth, quotes, col));
        self.heading = matches!(kind, Kind::Heading { .. });
        let path = Path { depth, quotes, cols };
        match kind {
            Kind::Fenced { kind: FenceKind::CodeBlock(marker), fence_length, .. } => {
                self.fence = Some(LazyFence {
                    marker,
                    width: fence_length,
                    path,
                });
            }
            Kind::Fenced { kind: FenceKind::Div, fence_length, .. } => {
                self.divs.get_or_insert_default().push(fence_length, path);
            }
            Kind::Definition { footnote: false, .. } => {
                let text = content.trim_start_matches([' ', '\t']);
                self.definition = Some(Box::new((path, base + len - text.len())));
            }
            _ => {}
        }
        self.open = (matches!(kind, Kind::Atom(Blankline)) && depth > 0).then_some(path);
    }

    /// The containers a line goes on in before it reads markers of its own, and where its rest
    /// starts; `None` for a line of an open fence, or its closer.
    fn resume(&mut self, content: &str, base: usize) -> Option<(Path, usize)> {
        if let Some(fence) = self.fence.take() {
            let (level, at) = fence.path.walk(content, base);
            if level < fence.path.depth {
                return Some((fence.path.prefix(level), at));
            }
            if fence.closed_by(&content[at..]) {
                self.open = Some(fence.path);
            } else {
                self.fence = Some(fence);
            }
            return None;
        }
        Some(self.open.take().map_or((Path::default(), 0), |open| {
            let (level, at) = open.walk(content, base);
            (open.prefix(level), at)
        }))
    }

    /// Whether the rest of a line at column `at`, after `depth` markers, goes on in the open
    /// paragraph without laziness. A skipped list item or footnote needs indentation past its marker.
    fn reached(&self, depth: u8, quotes: u64, at: usize, rest: &str) -> bool {
        let text = rest.trim_start_matches([' ', '\t']);
        let indent = at + rest.len() - text.len();
        !text.trim_start_matches(is_space).is_empty()
            && self.para.is_some_and(|(d, path, c)| {
                Self::reaches(depth, quotes, d, path) && (depth == d || indent > c)
            })
    }

    /// Whether a line of `depth` markers, all quotes, goes on in the paragraph after `d` markers:
    /// the line repeats its outer quotes, and the inner containers it skips go on by indentation.
    fn reaches(depth: u8, quotes: u64, d: u8, path: u64) -> bool {
        let all = |n: u8| if n >= 64 { u64::MAX } else { (1u64 << n) - 1 };
        depth <= d && quotes == all(depth) && path & all(depth) == quotes && path & all(d) & !all(depth) == 0
    }

    fn allows(&self) -> bool {
        (self.para.is_some() || self.heading) && !self.attributes
    }
}

/// carve-rs: the markers a line of the lazy reader stood behind, which of them are quotes, and
/// the column of each.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Path {
    depth: u8,
    quotes: u64,
    cols: [usize; Lazy::DEPTH as usize],
}

impl Path {
    /// How many of the markers a line at column `base` repeats, and where its rest starts: a
    /// quote repeats its marker, a list item or note goes on by indentation past its marker.
    fn walk(&self, content: &str, base: usize) -> (u8, usize) {
        let mut rest = content;
        for level in 0..self.depth {
            let at = content.len() - rest.len();
            if self.quotes & (1 << level) != 0 {
                let block = IdentifiedBlock::new(rest);
                if !matches!(block.kind, Kind::Blockquote { .. }) || block.span.end > rest.len() {
                    return (level, at);
                }
                rest = &rest[block.span.end..];
                continue;
            }
            let text = rest.trim_start_matches([' ', '\t']);
            let indent = base + content.len() - text.len();
            if indent <= self.cols[usize::from(level)] && !text.trim_matches(is_space).is_empty() {
                return (level, at);
            }
        }
        (self.depth, content.len() - rest.len())
    }

    /// The first `depth` markers.
    fn prefix(&self, depth: u8) -> Self {
        let mask = if depth >= 64 { u64::MAX } else { (1 << depth) - 1 };
        Self {
            depth,
            quotes: self.quotes & mask,
            cols: self.cols,
        }
    }

    /// The column of the innermost marker.
    fn col(&self) -> usize {
        self.depth.checked_sub(1).map_or(0, |l| self.cols[usize::from(l)])
    }
}

/// carve-rs: a code fence the lazy reader saw open, so its lines are no paragraph text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LazyFence {
    marker: u8,
    width: usize,
    path: Path,
}

impl LazyFence {
    fn closed_by(&self, rest: &str) -> bool {
        code_fence_line(rest)
            .is_some_and(|(ch, len, empty)| ch == self.marker && len >= self.width && empty)
    }
}

struct IdentifiedBlock<'s> {
    kind: Kind<'s>,
    span: std::ops::Range<usize>,
}

impl<'s> IdentifiedBlock<'s> {
    fn new(line: &'s str) -> Self {
        let l = line.len();

        let line = line.trim_start_matches(|c: char| is_space(c) && c != '\n');
        let indent = l - line.len();
        let line_t = line.trim_end_matches(is_space);

        let l = line.len();
        let lt = line_t.len();
        let mut chars = line.chars();

        let Some(first) = chars.next() else {
            return Self {
                kind: Kind::Atom(Blankline),
                span: indent..indent,
            };
        };

        match first {
            '\n' => Some((Kind::Atom(Blankline), indent..(indent + 1))),
            '#' => chars
                .find(|c| *c != '#')
                .is_none_or(is_space)
                .then(|| {
                    let level = line.bytes().take_while(|c| *c == b'#').count();
                    (Kind::Heading { level }, indent..(indent + level))
                }),
            '>' => {
                if chars.next().is_none_or(is_space) {
                    Some((
                        Kind::Blockquote {
                            lazy: Lazy::default(),
                            marker_col: indent,
                            literal: Vec::new(),
                            lines_seen: 1,
                        },
                        indent..(indent + 1),
                    ))
                } else {
                    None
                }
            }
            '{' => {
                if attr::valid(line) == lt {
                    Some((Kind::Atom(Attributes), indent..(indent + l)))
                } else {
                    // carve-rs: an unfinished block goes on over lines indented past it (djot.js).
                    let (state, _) = attr::resume(attr::State::Start, line);
                    (!matches!(state, attr::State::Done | attr::State::Invalid))
                        .then_some((
                            Kind::AttributeLines {
                                indent,
                                state,
                                dangling: false,
                            },
                            indent..(indent + l),
                        ))
                }
            }
            '|' => {
                if lt >= 2 && closes_row(line_t) {
                    Some((
                        Kind::Table {
                            caption: false,
                            blankline: false,
                        },
                        indent..indent,
                    ))
                } else {
                    None
                }
            }
            '[' => chars.as_str().find(']').and_then(|l| {
                if chars.as_str()[l + 1..].starts_with(':') {
                    let label = &chars.as_str()[0..l];
                    let rest = &chars.as_str()[l + 2..];
                    // djot.js: a note definition needs whitespace after `]:`, and a link
                    // definition line holds at most one destination token.
                    // djot.js `\[\^([^\]]+)\]:`: a bare `^` labels a link definition.
                    let footnote = label.len() > 1
                        && label.starts_with('^')
                        && rest
                            .chars()
                            .next()
                            .is_none_or(|c| matches!(c, ' ' | '\t' | '\r' | '\n'));
                    if !footnote && !Self::link_definition_line(label, rest) {
                        return None;
                    }
                    Some((
                        Kind::Definition {
                            indent,
                            footnote,
                            label: &label[usize::from(footnote)..],
                            last_blankline: false,
                            lazy: Lazy::default(),
                        },
                        0..(indent + 3 + l),
                    ))
                } else {
                    None
                }
            }),
            '-' | '*' if Self::is_thematic_break(chars.clone()) => {
                Some((Kind::Atom(ThematicBreak), indent..(indent + lt)))
            }
            b @ ('-' | '*' | '+') => {
                let separator = chars.next();
                separator
                    .is_none_or(|c| matches!(c, ' ' | '\t' | '\r' | '\n'))
                    .then(|| {
                        let task_list = separator == Some(' ') && chars.next() == Some('[')
                            && matches!(chars.next(), Some('x' | 'X' | ' '))
                            && chars.next() == Some(']')
                            && chars.next().is_none_or(is_space);
                        if task_list {
                            (
                                Kind::ListItem {
                                    indent,
                                    col: 0,
                                    ty: Task(b as u8),
                                    last_blankline: false,
                                    lazy: Lazy::default(),
                                    code_fence: None,
                                    list: None,
                                },
                                indent..(indent + 5),
                            )
                        } else {
                            (
                                Kind::ListItem {
                                    indent,
                                    col: 0,
                                    ty: Unordered(b as u8),
                                    last_blankline: false,
                                    lazy: Lazy::default(),
                                    code_fence: None,
                                    list: None,
                                },
                                indent..(indent + 1),
                            )
                        }
                    })
            },
            ':' if chars.clone().next().is_none_or(is_space) => Some((
                Kind::ListItem {
                    indent,
                    col: 0,
                    ty: Description,
                    last_blankline: false,
                    lazy: Lazy::default(),
                    code_fence: None,
                    list: None,
                },
                indent..(indent + 1),
            )),
            f @ ('`' | ':' | '~') => {
                let fence_length = 1 + (&mut chars).take_while(|c| *c == f).count();
                let spec =
                    &line_t[fence_length..].trim_start_matches(is_space);
                let valid_spec = if f == ':' {
                    spec
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
                } else {
                    !spec.bytes().any(is_space_byte)
                        && !spec.bytes().any(|c| c == b'`')
                };
                (valid_spec && fence_length >= 3).then(|| {
                    (
                        Kind::Fenced {
                            indent,
                            fence_length,
                            kind: match f {
                                ':' => FenceKind::Div,
                                _ => FenceKind::CodeBlock(f as u8),
                            },
                            spec,
                            has_closing_fence: false,
                            nested_raw: None,
                        },
                        indent..(indent + line.len()),
                    )
                })
            }
            _ => Self::maybe_ordered_list_item(line).map(|(num, style, len)| {
                (
                    Kind::ListItem {
                        indent,
                        col: 0,
                        ty: Ordered(num, style),
                        last_blankline: false,
                        lazy: Lazy::default(),
                        code_fence: None,
                        list: None,
                    },
                    indent..(indent + len),
                )
            }),
        }
        .map(|(kind, span)| Self { kind, span })
        .unwrap_or(Self {
            kind: Kind::Paragraph,
            span: indent..indent,
        })
    }

    /// djot.js `\[([^\]\r\n]*)\]:[ \t]*([^ \t\r\n]*)[\r\n]`: the rest of the
    /// opening line is one destination token at most. Not upstream (carve#7495): spaces
    /// and tabs may follow it.
    fn link_definition_line(label: &str, rest: &str) -> bool {
        let token = rest.trim_start_matches([' ', '\t']);
        let end = token.find([' ', '\t', '\r', '\n']).unwrap_or(token.len());
        let after = token[end..].trim_start_matches([' ', '\t']);
        !label.contains(['\r', '\n']) && matches!(after.chars().next(), None | Some('\r' | '\n'))
    }

    fn is_thematic_break(chars: std::str::Chars) -> bool {
        let mut n = 1;
        for c in chars {
            if matches!(c, '-' | '*') {
                n += 1;
            } else if !is_space(c) {
                return false;
            }
        }
        n >= 3
    }

    fn maybe_ordered_list_item(line: &str) -> Option<(ListNumber, crate::jotdown::OrderedListStyle, usize)> {
        fn is_roman_lower_digit(c: char) -> bool {
            matches!(c, 'i' | 'v' | 'x' | 'l' | 'c' | 'd' | 'm')
        }

        fn is_roman_upper_digit(c: char) -> bool {
            matches!(c, 'I' | 'V' | 'X' | 'L' | 'C' | 'D' | 'M')
        }

        let mut chars = line.chars();
        let mut first = chars.next().unwrap();

        let start_paren = first == '(';
        if start_paren {
            first = chars.next()?;
        }

        let numbering = if first.is_ascii_digit() {
            Decimal
        } else if is_roman_lower_digit(first) {
            // prioritize roman for now if ambiguous
            RomanLower
        } else if is_roman_upper_digit(first) {
            RomanUpper
        } else if first.is_ascii_lowercase() {
            AlphaLower
        } else if first.is_ascii_uppercase() {
            AlphaUpper
        } else {
            return None;
        };

        let max_len = match numbering {
            AlphaLower | AlphaUpper => 1,
            Decimal => 19,
            RomanLower | RomanUpper => 13,
        };

        let chars_num = chars.clone();
        let len_num = 1 + chars_num
            .clone()
            .take(max_len - 1)
            .take_while(|c| match numbering {
                Decimal => c.is_ascii_digit(),
                AlphaLower => c.is_ascii_lowercase(),
                AlphaUpper => c.is_ascii_uppercase(),
                RomanLower => is_roman_lower_digit(*c),
                RomanUpper => is_roman_upper_digit(*c),
            })
            .count();

        let post_num = chars.nth(len_num - 1)?;
        let style = if start_paren {
            if post_num == ')' {
                ParenParen
            } else {
                return None;
            }
        } else if post_num == ')' {
            Paren
        } else if post_num == '.' {
            Period
        } else {
            return None;
        };
        let len_style = usize::from(start_paren) + 1;

        if chars.next().is_none_or(is_space) {
            let len = len_num + len_style;
            Some((
                ListNumber {
                    numbering,
                    value: numbering.parse_number(style.number(&line[..len])),
                    single_letter: len_num == 1,
                },
                style,
                len,
            ))
        } else {
            None
        }
    }
}

impl<'s> Kind<'s> {
    /// The line count of a paragraph whose first `raw` lines are taken and whose line `raw`
    /// joins whatever it holds; `rest` starts at line 1.
    fn paragraph_after<I: Iterator<Item = &'s str>>(rest: I, raw: usize) -> usize {
        let mut para = Kind::Paragraph;
        raw + 1 + rest.skip(raw).take_while(|l| para.continues(l)).count()
    }

    /// Determine if a line continues the block.
    fn continues(&mut self, line: &'s str) -> bool {
        match self {
            Self::AttributeLines {
                indent,
                state,
                dangling,
            } => {
                let ws = line.len() - line.trim_start_matches([' ', '\t']).len();
                if *state == attr::State::Done
                    || (*state == attr::State::Invalid && !*dangling)
                    || ws <= *indent
                    || line.trim_matches(is_space).is_empty()
                {
                    return false;
                }
                if *dangling {
                    return true;
                }
                let (next, n) = attr::resume(*state, line);
                // A block that ends before other text on its line is no attribute block.
                *state = if next == attr::State::Done && !line[n..].trim_matches(is_space).is_empty() {
                    attr::State::Invalid
                } else {
                    *dangling = next == attr::State::Invalid
                        && (line.as_bytes()[n - 1] == b'\n' || !line[n..].trim_matches(is_space).is_empty());
                    next
                };
                true
            }
            Self::Atom(..)
            | Self::Fenced {
                has_closing_fence: true,
                ..
            } => false,
            Self::Blockquote { lazy, marker_col, literal, lines_seen } => {
                let next = IdentifiedBlock::new(line);
                let indented = line.starts_with([' ', '\t']);
                if indented
                    && lazy.unfinished_attributes
                    && matches!(next.kind, Self::Blockquote { .. })
                {
                    literal.push(*lines_seen);
                }
                *lines_seen += 1;
                match next.kind {
                    Self::Blockquote { .. } => {
                        lazy.step_quoted(&line[next.span.end..], next.span.start > *marker_col);
                        true
                    }
                    Self::Paragraph
                        if lazy.allows() && !table_candidate(line) && !caret_paragraph(line) =>
                    {
                        lazy.step(line);
                        true
                    }
                    _ => false,
                }
            }
            Self::Heading { level } => {
                let next = IdentifiedBlock::new(line).kind;
                (matches!(next, Self::Paragraph) && !caret_paragraph(line))
                    || matches!(next, Self::Heading { level: l } if l == *level )
            }
            Self::Paragraph | Self::Table { caption: true, .. } => !line
                .trim_matches(is_space)
                .is_empty(),
            Self::ListItem {
                indent,
                col,
                ty,
                last_blankline,
                lazy,
                code_fence,
                list,
            } => {
                let line_t = line.trim_start_matches(is_space);
                let whitespace = line.len() - line_t.len();
                let next = IdentifiedBlock::new(line).kind;
                let list_holds = list.is_none_or(|l| l.holds(line, whitespace, &next));
                let right_of_marker = whitespace > *col;
                if let Some((marker, width)) = *code_fence {
                    let inside = list_holds
                        && (right_of_marker || matches!(next, Self::Atom(Blankline)));
                    if !inside {
                        return false;
                    }
                    // Keeps the lazy reader's own fence in step, so it closes with this one.
                    lazy.step(line);
                    if code_fence_line(line).is_some_and(|(ch, len, empty)| {
                        ch == marker && len >= width && empty
                    }) {
                        *code_fence = None;
                    }
                    *last_blankline = matches!(next, Self::Atom(Blankline));
                    return true;
                }
                let para = !*last_blankline
                    && lazy.allows()
                    && matches!(next, Self::Paragraph)
                    && !table_candidate(line);
                let under_width_attribute = matches!(next, Self::Atom(Attributes))
                    && !matches!(ty, ListType::Description)
                    && lazy.para.is_some_and(|(depth, _, _)| {
                        (depth == 0 && whitespace == lazy.content_col)
                            || (depth > 0
                                && lazy.content_col > 2
                                && whitespace < lazy.content_col)
                    });
                let fence_before = lazy.fence;
                if !under_width_attribute {
                    lazy.step(line);
                }
                *last_blankline = matches!(next, Self::Atom(Blankline));
                let inside = *last_blankline || (right_of_marker && list_holds) || para;
                // Only a line the lazy reader opens a fence on opens one: a fence line in the
                // paragraph is text, and a nested fence's closer opens nothing (carve-rs#5673).
                if inside {
                    *code_fence = code_fence_opener(line).filter(|_| {
                        fence_before.is_none() && lazy.fence.is_some_and(|f| f.path.depth == 0)
                    });
                }
                inside
            }
            Self::Definition {
                indent,
                footnote: true,
                last_blankline,
                lazy,
                ..
            } => {
                let next = IdentifiedBlock::new(line).kind;
                let line_t = line.trim_start_matches(is_space);
                let whitespace = line.len() - line_t.len();
                let cont_para =
                    !*last_blankline && lazy.allows() && matches!(next, Self::Paragraph);
                lazy.step(line);
                *last_blankline = matches!(next, Self::Atom(Blankline));
                whitespace > *indent || *last_blankline || cont_para
            }
            // carve-rs: a destination line continues only right of the definition's `[` (djot.js).
            Self::Definition { indent, .. } => {
                let blankline = line
                    .trim_matches(is_space)
                    .is_empty();
                let whitespace = line.len() - line.trim_start_matches([' ', '\t']).len();
                whitespace > *indent
                    && !blankline
                    && IdentifiedBlock::link_definition_line("", line)
            }
            Self::Fenced {
                fence_length,
                kind,
                has_closing_fence,
                nested_raw,
                ..
            } => {
                fence_line(line, *fence_length, *kind, has_closing_fence, nested_raw);
                true
            }
            Self::Table { caption, blankline } => {
                let line_t = line.trim_matches(is_space);
                if line_t.is_empty() {
                    *blankline = true;
                    true
                } else if table_comment(line_t) {
                    *blankline = true;
                    true
                } else if line_t.starts_with("^ ") || line_t.starts_with("^\t") {
                    *caption = true;
                    true
                } else {
                    !*blankline && line_t.starts_with('|') && closes_row(line_t)
                }
            }
        }
    }
}

/// carve-rs: the byte column of `at` on its source line.
fn column(src: &str, at: usize) -> usize {
    at - src[..at].rfind('\n').map_or(0, |p| p + 1)
}

/// carve-rs: the column of `at` on its source line in UTF-16 units, as djot.js counts it.
fn utf16_column(src: &str, at: usize) -> usize {
    src[at - column(src, at)..at].encode_utf16().count()
}

/// A Djot code fence in a list item's content, including its marker width.
fn code_fence_line(line: &str) -> Option<(u8, usize, bool)> {
    let text = line.trim_start_matches(|c: char| is_space(c) && c != '\n');
    if !(text.starts_with("```") || text.starts_with("~~~")) {
        return None;
    }
    match IdentifiedBlock::new(line).kind {
        Kind::Fenced {
            kind: FenceKind::CodeBlock(marker),
            fence_length,
            spec,
            ..
        } => Some((marker, fence_length, spec.is_empty())),
        _ => None,
    }
}

/// Where in `line` its last container marker starts, as the last `-` in `1. - - a`.
fn last_marker_offset(line: &str) -> Option<usize> {
    let mut at = 0;
    let mut last = None;
    loop {
        let rest = &line[at..];
        let block = IdentifiedBlock::new(rest);
        let (Kind::ListItem { .. } | Kind::Definition { .. } | Kind::Blockquote { .. }) = block.kind else {
            return last;
        };
        last = Some(at + rest.len() - rest.trim_start_matches(is_space).len());
        at += block.span.end;
    }
}

/// The code fence open in a list item. djot.js strips code lines only up to the fence's own
/// column, so a fence opened left of the content column caps what the item may strip. A fence
/// inside a nested list item closes with that item, at a line not indented past its marker.
struct FenceCap {
    open: Option<OpenFence>,
    nested_marker: Option<usize>,
}

#[derive(Clone, Copy)]
struct OpenFence {
    marker: u8,
    width: usize,
    cap: usize,
    nested: bool,
}

impl FenceCap {
    /// Starts with what the marker line opens: a fence, or a nested item at `column`.
    fn new(first: Option<(&str, usize)>) -> Self {
        let open = first.and_then(|(line, _)| code_fence_opener(line)).map(|(marker, width)| {
            OpenFence {
                marker,
                width,
                cap: usize::MAX,
                nested: false,
            }
        });
        let nested_marker = first.and_then(|(line, column)| {
            matches!(IdentifiedBlock::new(line).kind, Kind::ListItem { .. }).then_some(column)
        });
        Self { open, nested_marker }
    }

    /// The most the item may strip from `line`, given its leading `whitespace`.
    fn step(&mut self, line: &str, whitespace: usize, content_width: usize) -> usize {
        let blank = line.trim_matches(is_space).is_empty();
        if self.nested_marker.is_some_and(|marker| !blank && whitespace <= marker) {
            self.nested_marker = None;
            if self.open.is_some_and(|fence| fence.nested) {
                self.open = None;
            }
        }
        if let Some(fence) = self.open {
            if code_fence_line(line).is_some_and(|(ch, len, empty)| {
                ch == fence.marker && len >= fence.width && empty
            }) {
                self.open = None;
            }
            return fence.cap;
        }
        if self.nested_marker.is_none()
            && whitespace >= content_width
            && matches!(IdentifiedBlock::new(line).kind, Kind::ListItem { .. })
        {
            self.nested_marker = Some(whitespace);
        } else if let Some((marker, width)) = code_fence_opener(line) {
            self.open = Some(OpenFence {
                marker,
                width,
                cap: if whitespace < content_width { whitespace } else { usize::MAX },
                nested: self.nested_marker.is_some(),
            });
        }
        usize::MAX
    }
}

fn code_fence_opener(line: &str) -> Option<(u8, usize)> {
    code_fence_line(line).map(|(marker, width, _)| (marker, width))
}

/// carve-rs: whether the row `line` ends in a `|` outside a code span; an unclosed span takes the
/// rest of the line (djot.js), so the line is then no row.
/// One line inside a fenced block: a matching fence closes it, and in a div a
/// nested code block keeps its lines from doing so.
fn fence_line(
    line: &str,
    fence_length: usize,
    kind: FenceKind,
    closing: &mut bool,
    nested: &mut Option<(u8, usize, bool)>,
) {
    let Kind::Fenced {
        kind: k,
        fence_length: l,
        spec,
        ..
    } = IdentifiedBlock::new(line).kind
    else {
        if kind == FenceKind::Div && nested.is_none() {
            *nested = marked_code_fence(line).map(|(c, l)| (c, l, true));
        }
        return;
    };
    if let Some((c, nested_l, marked)) = *nested {
        if marked
            && k == FenceKind::Div
            && !line.starts_with([' ', '\t'])
            && l >= fence_length
            && spec.is_empty()
        {
            // A marker-line code fence belongs to its item. A column-zero div
            // closer is outside that item even when the code fence was unclosed.
            *nested = None;
            *closing = true;
        } else if FenceKind::CodeBlock(c) == k && l >= nested_l && spec.is_empty() {
            *nested = None;
        }
    } else if k == kind {
        *closing = l >= fence_length && spec.is_empty();
    } else if let (FenceKind::Div, FenceKind::CodeBlock(c)) = (kind, k) {
        *nested = Some((c, l, false));
    }
}

/// A code fence opened behind list item or note markers, as in `- ````.
fn marked_code_fence(line: &str) -> Option<(u8, usize)> {
    let mut rest = line;
    let mut marked = false;
    loop {
        let block = IdentifiedBlock::new(rest);
        match block.kind {
            Kind::ListItem { .. }
            | Kind::Definition {
                footnote: true, ..
            } => {
                marked = true;
                rest = &rest[block.span.end..];
            }
            Kind::Fenced {
                kind: FenceKind::CodeBlock(c),
                fence_length,
                ..
            } if marked => return Some((c, fence_length)),
            _ => return None,
        }
    }
}

/// A pipe-delimited line opens a Djot table attempt, even if an escaped
/// closing pipe later makes it paragraph text. It cannot continue a list lazily.
/// A caret after another block is a caption only when that block is a table.
fn caret_paragraph(line: &str) -> bool {
    line.strip_prefix('^')
        .is_some_and(|rest| rest.starts_with([' ', '\t']))
}

/// A comment-only attribute line changes no Djot table content or caption adjacency.
fn table_comment(line: &str) -> bool {
    line.starts_with("{%") && attr::valid(line) == line.len()
}

fn table_candidate(line: &str) -> bool {
    let trimmed = line.trim_matches(is_space);
    trimmed.starts_with('|') && trimmed.ends_with('|')
}

fn closes_row(line: &str) -> bool {
    if !line.ends_with('|') {
        return false;
    }
    let (pipes, verbatim) = row_pipes(line);
    !verbatim && pipes.last() == Some(&(line.len() - 1))
}

/// The offsets of the cell-ending pipes in `row` after its opening `|`, and whether verbatim is
/// still open at its end. djot.js ends a cell at a `|` unless the cell is in verbatim or a
/// backslash precedes the pipe; an attribute being read hides its backticks but not its pipes.
fn row_pipes(row: &str) -> (Vec<usize>, bool) {
    let b = row.as_bytes();
    let mut pipes = Vec::new();
    let mut i = 1;
    let mut verbatim = None;
    while i < b.len() {
        let c = b[i];
        if c == b'`' {
            let run = b[i..].iter().take_while(|&&c| c == b'`').count();
            verbatim = match verbatim {
                None => Some(run),
                Some(n) if n == run => None,
                open => open,
            };
            i += run;
        } else if verbatim.is_some() {
            i += 1;
        } else if c == b'\\' && b.get(i + 1).is_some_and(u8::is_ascii_punctuation) {
            i += 2;
        } else if c == b'{' {
            i += attribute_skip(&row[i..]);
        } else {
            if c == b'|' && b[i - 1] != b'\\' {
                pipes.push(i);
            }
            i += 1;
        }
    }
    (pipes, verbatim.is_some())
}

/// The bytes an attribute opening at `{` covers in a row: up to the next `|`, which ends the cell
/// first, else the whole attribute, else only the `{` when it is no attribute.
fn attribute_skip(rest: &str) -> usize {
    let (state, n) = attr::resume(attr::State::Start, rest);
    match rest[..n].find('|') {
        Some(pipe) => pipe,
        None if matches!(state, attr::State::Done) => n,
        None => 1,
    }
}

/// Similar to `std::str::split('\n')` but newline is included and spans are used instead of `str`.
fn lines(src: &str) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
    let mut chars = src.chars();
    std::iter::from_fn(move || {
        if chars.as_str().is_empty() {
            None
        } else {
            let start = src.len() - chars.as_str().len();
            chars.find(|c| *c == '\n');
            let end = src.len() - chars.as_str().len();
            if start == end { None } else { Some(start..end) }
        }
    })
}

/// djot.js block whitespace: a form feed is content, not space.
fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n')
}

fn is_space_byte(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\r' | b'\n')
}

/// The first child of a description item that can become its term.
fn term_candidate(events: &[Event<'_>], from: usize) -> Option<usize> {
    let mut skip = 0usize;
    for (at, e) in events.iter().enumerate().skip(from) {
        match e.kind {
            EventKind::Enter(Node::Container(Container::Footnote { .. }) | Node::Leaf(LinkDefinition { .. })) => {
                skip += 1;
            }
            EventKind::Enter(_) if skip > 0 => skip += 1,
            EventKind::Exit(_) if skip > 0 => skip -= 1,
            _ if skip > 0 => {}
            EventKind::Atom(Blankline | Attributes | AttributesMore) | EventKind::Stale => {}
            _ => return Some(at),
        }
    }
    None
}
