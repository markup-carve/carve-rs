//! C2-W-088: the kind of a reported opener, and every potential opener of that
//! kind in the leaf block that holds it. Adjacent text nodes are read as one
//! run of text, as the parser reads them.

use super::hard_break_div::uses_hard_break_opener;
use super::node::{
    N, children, has, id, is_break, is_inline_parent, name_field, outer_text, s, text,
};
use super::state::Writer;
use crate::ast::NodeKind;
use crate::chars::is_word_or_mark;
use crate::hash::AddrMap;
use crate::inline::sigil_name;
use crate::view::Arr;
use crate::write::grammar::{self, byte, ch};
use crate::write::node::kind;

/// What stands on either side of a run of text.
#[derive(Clone, Copy, PartialEq)]
enum Edge {
    /// A line start or end: a block edge or a break.
    Line,
    /// The markup of another inline node.
    Markup,
    /// A bare name before the run, which shows its last character (C2-I-047).
    Name(char),
    /// A hard break written with its backslash (C2-I-047: no whitespace).
    Backslash,
    /// A no-break space node, whitespace in every flanking test (C2-I-011).
    Space,
}

/// Adjacent text nodes of one block, as one string.
struct Run<'t> {
    text: String,
    /// Each text node and the offset in `text` where it starts.
    nodes: Vec<(N<'t>, usize)>,
    before: Edge,
    after: Edge,
    /// Whether a smart dash node stands directly before the run: its hyphens join the run (C2-W-099).
    after_dash: bool,
    /// Whether a smart dash node stands directly after the run.
    before_dash: bool,
    /// The first character of the markup written directly after the run, where the tree decides it.
    follow: Option<char>,
}

impl Run<'_> {
    fn line_start(&self) -> bool {
        self.before == Edge::Line
    }

    /// A lone hyphen at an edge of the run that goes on into a dash node beside it (C2-I-111).
    fn beside_dash(&self, at: usize) -> bool {
        let b = self.text.as_bytes();
        if b.get(at) != Some(&byte::HYPHEN)
            || before(b, at, 1) == Some(byte::HYPHEN)
            || b.get(at + 1) == Some(&byte::HYPHEN)
        {
            return false;
        }
        (at == 0 && self.after_dash) || (at + 1 == b.len() && self.before_dash)
    }
}

pub struct KindBlocks<'t> {
    /// The runs of each block.
    blocks: Vec<Vec<Run<'t>>>,
    /// The block, run and offset in the run of each text node.
    owners: AddrMap<usize, (usize, usize, usize)>,
    /// Whether each block holds a reference whose spelling C2-W-075 may restore after the rounds.
    references: Vec<bool>,
    /// Whether a node of the blocks is lost, or a field of one.
    has_loss: bool,
}

impl<'t> KindBlocks<'t> {
    /// The text runs of each leaf block of `group`.
    pub fn new(w: &Writer<'_>, group: Arr<'t>, has_loss: bool) -> Self {
        let mut blocks = Self {
            blocks: Vec::new(),
            owners: AddrMap::default(),
            references: Vec::new(),
            has_loss,
        };
        let mut pending: Vec<(N<'t>, bool)> = group.iter().map(|n| (n, false)).collect();
        while let Some((node, bare)) = pending.pop() {
            blocks.has_loss |= w.is_lost(node);
            let (title, caption) = outer_text(node);
            if let Some(title) = title {
                blocks.add(w, title.iter(), bare);
            }
            pending.extend(caption.map(|n| (n, bare)));
            if is_inline_parent(node) {
                blocks.add(w, children(node).iter(), bare);
                continue;
            }
            // C2-W-080: below a hard-break opener and in a line block a hard break is the bare line ending.
            let bare = bare
                || kind(node) == NodeKind::LineBlock
                || (kind(node) == NodeKind::Div && uses_hard_break_opener(w, node));
            pending.extend(children(node).iter().map(|n| (n, bare)));
        }
        blocks.forget_names();
        blocks
    }

    /// The text runs of `nodes`, the inline content of one construct inside a
    /// leaf block: markup stands on either side of it.
    pub fn content(w: &Writer<'_>, nodes: &[N<'t>], has_loss: bool) -> Self {
        let mut blocks = Self {
            blocks: Vec::new(),
            owners: AddrMap::default(),
            references: Vec::new(),
            has_loss,
        };
        blocks.add(w, nodes.iter().copied(), false);
        blocks.forget_names();
        blocks
    }

    /// A loss keeps the group from reading back. The repairs beside it need each delimiter behind a name as an
    /// opener of its kind, to tell it from the repair of a node (C2-W-117).
    fn forget_names(&mut self) {
        if !self.has_loss {
            return;
        }
        for run in self.blocks.iter_mut().flatten() {
            if matches!(run.before, Edge::Name(_)) {
                run.before = Edge::Markup;
            }
        }
    }

    /// Adds the inline content `nodes` as one block.
    fn add(
        &mut self,
        w: &Writer<'_>,
        nodes: impl Iterator<Item = N<'t>> + Clone,
        bare_breaks: bool,
    ) {
        let mut runs = Vec::new();
        let (mut edge, mut joined) = (Edge::Line, false);
        collect(
            nodes.clone(),
            &mut runs,
            &mut edge,
            &mut joined,
            bare_breaks,
        );
        if joined && let Some(last) = runs.last_mut() {
            last.after = Edge::Line;
        }
        for (r, run) in runs.iter().enumerate() {
            for &(n, start) in &run.nodes {
                self.owners.insert(id(n), (self.blocks.len(), r, start));
            }
        }
        self.blocks.push(runs);
        if !self.has_loss {
            let mut scan = LossScan::new(w);
            self.has_loss = nodes.clone().any(|node| scan.finds_loss(node));
        }
        self.references.push(has_reference(nodes));
    }

    pub fn has_reference(&self, block: usize) -> bool {
        self.references.get(block).copied().unwrap_or(false)
    }

    pub fn block_of(&self, node: N<'_>) -> Option<usize> {
        self.owners.get(&id(node)).map(|&(block, _, _)| block)
    }

    /// The kind of the opener escaped at `at` of `node`: `L` and the shape for
    /// a line start, else the escaped character, with the mark of a braced
    /// opener, and `--` for the second hyphen of a run (C2-W-090, C2-W-099).
    pub fn key(&self, node: N<'_>, at: usize, line: bool) -> Option<String> {
        let &(block, r, start) = self.owners.get(&id(node))?;
        let run = self.blocks.get(block)?.get(r)?;
        let at = start + at;
        let b = run.text.as_bytes();
        if line {
            let line_start = run.text.get(..at)?.rfind('\n').map_or(0, |p| p + 1);
            return Some(format!("L{}", line_shape(run.text.get(line_start..)?)));
        }
        let ch = *b.get(at)?;
        if ch == byte::LBRACE {
            return Some(brace_key(run, at));
        }
        if ch == byte::HYPHEN
            && (before(b, at, 1) == Some(byte::HYPHEN)
                || (at == 0 && run.after_dash)
                || run.beside_dash(at))
        {
            return Some(grammar::HYPHEN_RUN.into());
        }
        Some(char::from(ch).to_string())
    }

    /// A reported escape at the first byte of a line can report its line
    /// kind, including after a break inside one text value.
    pub fn line_key(&self, node: N<'_>, at: usize) -> Option<String> {
        let &(block, r, start) = self.owners.get(&id(node))?;
        let run = self.blocks.get(block)?.get(r)?;
        let offset = start + at;
        let bytes = run.text.as_bytes();
        let first =
            offset == 0 && run.line_start() || offset > 0 && bytes.get(offset - 1) == Some(&b'\n');
        if !first {
            return None;
        }
        let &mark = bytes.get(offset)?;
        if crate::tables::WRITER_LINE_TRIGGERS
            .get(usize::from(mark))
            .copied()
            .unwrap_or(0)
            == 0
        {
            return None;
        }
        if mark == byte::LBRACE && brace_key(run, offset) != "{" {
            return None;
        }
        Some(format!("L{}", line_shape(run.text.get(offset..)?)))
    }

    /// A brace of the bare `{` kind at the start of a block or line reports its line kind.
    pub fn starts_line_brace(&self, node: N<'_>, at: usize) -> bool {
        let Some(&(block, r, start)) = self.owners.get(&id(node)) else {
            return false;
        };
        let Some(run) = self.blocks.get(block).and_then(|b| b.get(r)) else {
            return false;
        };
        start + at == 0
            && run.line_start()
            && run.text.as_bytes().first() == Some(&byte::LBRACE)
            && brace_key(run, 0) == "{"
    }

    /// Each text node of block `block` with an offset of an opener of kind `key`.
    pub fn openers(&self, block: usize, key: &str) -> Vec<(N<'t>, usize)> {
        let mut out = Vec::new();
        for run in self.blocks.get(block).into_iter().flatten() {
            for at in run_offsets(key, run) {
                let i = run.nodes.partition_point(|&(_, start)| start <= at);
                if let Some(&(n, start)) = i.checked_sub(1).and_then(|i| run.nodes.get(i)) {
                    out.push((n, at - start));
                }
            }
        }
        out
    }
}

/// Whether a link or image below `nodes` names a reference key.
fn has_reference<'t>(nodes: impl IntoIterator<Item = N<'t>>) -> bool {
    let mut pending: Vec<N<'t>> = nodes.into_iter().collect();
    while let Some(node) = pending.pop() {
        if matches!(kind(node), NodeKind::Link | NodeKind::Image) && has(node, "key") {
            return true;
        }
        pending.extend(children(node).iter());
    }
    false
}

/// Adds the text runs of `nodes`; `joined` is true while the last leaf was text.
fn collect<'t>(
    nodes: impl IntoIterator<Item = N<'t>>,
    runs: &mut Vec<Run<'t>>,
    edge: &mut Edge,
    joined: &mut bool,
    bare_breaks: bool,
) {
    let mut prev: Option<N<'t>> = None;
    for node in nodes {
        // C2-A-175: small caps are written as their content, so no markup stands at their edges.
        if kind(node) == NodeKind::SmallCaps {
            collect(children(node), runs, edge, joined, bare_breaks);
            prev = Some(node);
            continue;
        }
        let after_dash = prev.is_some_and(grammar::is_dash);
        prev = Some(node);
        if kind(node) == NodeKind::Text {
            match runs.last_mut().filter(|_| *joined) {
                Some(run) => {
                    run.nodes.push((node, run.text.len()));
                    run.text.push_str(text(node));
                }
                None => runs.push(Run {
                    text: text(node).to_string(),
                    nodes: vec![(node, 0)],
                    before: *edge,
                    after: Edge::Markup,
                    after_dash,
                    before_dash: false,
                    follow: None,
                }),
            }
            *joined = true;
            continue;
        }
        let at = if is_break(Some(node)) {
            Edge::Line
        } else if kind(node) == NodeKind::NonBreakingSpace {
            Edge::Space
        } else {
            Edge::Markup
        };
        if *joined && let Some(run) = runs.last_mut() {
            run.after = if kind(node) == NodeKind::HardBreak && !bare_breaks {
                Edge::Backslash
            } else {
                at
            };
            run.before_dash = grammar::is_dash(node);
            run.follow = opening_char(node);
        }
        *joined = false;
        *edge = at;
        if at == Edge::Markup {
            collect(children(node), runs, edge, joined, bare_breaks);
            if *joined && let Some(run) = runs.last_mut() {
                run.after = Edge::Markup;
                run.follow = closing_char(node);
            }
            *joined = false;
            *edge = name_end(node).map_or(Edge::Markup, Edge::Name);
        }
    }
}

/// The last character of a mention, tag or abbreviation that is written as its bare name.
fn name_end(node: N<'_>) -> Option<char> {
    let field = match kind(node) {
        NodeKind::Abbreviation => "key",
        _ => name_field(node)?,
    };
    // An attribute block ends the spelling of a name that has one.
    if holds_attributes(node) {
        return None;
    }
    s(node, field)?.chars().next_back()
}

/// Looks for a node that does not read back in the inline content of one block, in the order of the source: a reported
/// loss, or a name whose own characters or neighbors make it another text.
struct LossScan<'w, 'a> {
    w: &'w Writer<'a>,
    /// The character written directly before the node. It keeps a sigil from opening a name (C2-I-090).
    before: Option<char>,
    /// The last character of the text before the node, across the edges of elements (C2-I-099).
    flow: Option<char>,
    /// Whether a mention or a tag stands directly before the node: a word character goes on in its name (C2-I-092).
    is_behind_name: bool,
    is_behind_term: bool,
}

impl<'w, 'a> LossScan<'w, 'a> {
    fn new(w: &'w Writer<'a>) -> Self {
        Self {
            w,
            before: None,
            flow: None,
            is_behind_name: false,
            is_behind_term: false,
        }
    }

    fn finds_loss(&mut self, node: N<'_>) -> bool {
        // Small caps and ruby leave their content in their place (C2-A-175).
        if self.w.is_lost(node) || matches!(kind(node), NodeKind::SmallCaps | NodeKind::Ruby) {
            return true;
        }
        if let Some(field) = name_field(node) {
            return self.loses_name(s(node, field).unwrap_or_default());
        }
        match kind(node) {
            NodeKind::Comment => false,
            NodeKind::Text => self.loses_word(text(node), false),
            NodeKind::Abbreviation => {
                let key = s(node, "key").unwrap_or_default();
                !is_term(key) || holds_attributes(node) || self.loses_word(key, true)
            }
            _ => self.loses_below(node),
        }
    }

    fn loses_name(&mut self, name: &str) -> bool {
        let is_lost =
            self.before.is_some_and(is_word_or_mark) || sigil_name(name, 0) != Some(name.len());
        self.pass(name.chars().next_back(), None);
        self.is_behind_name = true;
        is_lost
    }

    /// Whether the text or the term `word` goes on in the name or the term before it, or a term goes on in the text
    /// before it.
    fn loses_word(&mut self, word: &str, is_term: bool) -> bool {
        let Some(last) = word.chars().next_back() else {
            return false;
        };
        let is_glued = self.is_behind_name
            || self.is_behind_term
            || is_term && self.flow.is_some_and(is_word_or_mark);
        self.pass(Some(last), Some(last));
        self.is_behind_term = is_term;
        is_glued && word.starts_with(is_word_or_mark)
    }

    fn loses_below(&mut self, node: N<'_>) -> bool {
        let is_apart = children(node).is_empty()
            || matches!(kind(node), NodeKind::Image | NodeKind::InlineFootnote);
        self.enter(is_apart);
        let is_lost = children(node).iter().any(|child| self.finds_loss(child));
        self.enter(is_apart);
        is_lost
    }

    /// Passes the edge of an element, where the text goes on unless the element stands apart from it.
    fn enter(&mut self, is_apart: bool) {
        (self.before, self.is_behind_name) = (None, false);
        if is_apart {
            self.pass(None, None);
        }
    }

    fn pass(&mut self, before: Option<char>, flow: Option<char>) {
        (self.before, self.flow) = (before, flow);
        (self.is_behind_name, self.is_behind_term) = (false, false);
    }
}

fn holds_attributes(node: N<'_>) -> bool {
    ["attrs", "lang", "dir"]
        .iter()
        .any(|field| has(node, field))
}

/// Whether a definition can spell `key` as its term (C2-B-084).
fn is_term(key: &str) -> bool {
    !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// The first character a node is written with, where its form does not change it.
fn opening_char(node: N<'_>) -> Option<char> {
    match kind(node) {
        k if grammar::delimiter(k).is_some() && grammar::bare_mark(k).is_none() => Some(ch::LBRACE),
        NodeKind::Span | NodeKind::Link | NodeKind::FootnoteRef => Some(ch::LBRACKET),
        NodeKind::Code => Some(ch::TICK),
        _ => None,
    }
}

/// The first character of the closer of a node, the same in its bare and braced forms.
fn closing_char(node: N<'_>) -> Option<char> {
    match kind(node) {
        NodeKind::Span | NodeKind::Link | NodeKind::InlineFootnote => Some(ch::RBRACKET),
        k => grammar::delimiter(k).map(char::from),
    }
}

/// The shape of a line opener: its first character, or `0` and the delimiter
/// for an ordered marker.
fn line_shape(value: &str) -> String {
    let end = grammar::alphanumeric_prefix(value);
    if end > 0 {
        return format!(
            "0{}",
            value
                .get(end..)
                .and_then(|r| r.chars().next())
                .map_or(String::new(), String::from)
        );
    }
    value.chars().next().map_or(String::new(), String::from)
}

/// The byte `k` places before `at`.
/// carve-js#5550: a brace opens a braced kind only before a braced mark; a
/// brace that ends its text takes the mark behind it.
fn brace_key(run: &Run<'_>, at: usize) -> String {
    let mark = match run.text.as_bytes().get(at + 1) {
        Some(&m) if grammar::is_braced_mark(m) || grammar::COMMENT_MARKS.has(m) => {
            Some(char::from(m))
        }
        Some(_) => None,
        None => run.follow,
    };
    mark.map_or_else(|| "{".into(), |mark| format!("{{{mark}"))
}

fn before(b: &[u8], at: usize, k: usize) -> Option<u8> {
    at.checked_sub(k).and_then(|i| b.get(i)).copied()
}

fn run_offsets(key: &str, run: &Run<'_>) -> Vec<usize> {
    if key.starts_with('L') {
        return line_offsets(key, run);
    }
    if key == grammar::HYPHEN_RUN {
        return dash_offsets(run);
    }
    mark_offsets(key, run)
}

fn line_offsets(key: &str, run: &Run<'_>) -> Vec<usize> {
    let mut offsets = Vec::new();
    let mut start = 0;
    for line in run.text.split_inclusive('\n') {
        let value = line.strip_suffix('\n').unwrap_or(line);
        if (start > 0 || run.line_start()) && format!("L{}", line_shape(value)) == key {
            offsets.extend(
                line_marker_offsets(key, value)
                    .into_iter()
                    .map(|at| start + at),
            );
        }
        start += line.len();
    }
    offsets
}

fn line_marker_offsets(key: &str, value: &str) -> Vec<usize> {
    if value.is_empty() {
        return Vec::new();
    }
    if key.starts_with("L0") {
        return grammar::ordered_offset(value).into_iter().collect();
    }
    // The failed parse already reported this line kind. A sibling line need
    // only start with its marker; it need not open a block on its own.
    vec![grammar::hyphen_shift(value)]
}

fn dash_offsets(run: &Run<'_>) -> Vec<usize> {
    let b = run.text.as_bytes();
    // C2-W-088: a single hyphen is no potential opener of this kind, unless a dash node beside it extends it.
    (0..b.len())
        .filter(|&at| {
            grammar::hyphen_target(b, at)
                || (at == 0 && run.after_dash && b.get(at) == Some(&byte::HYPHEN))
                || run.beside_dash(at)
        })
        .collect()
}

fn mark_offsets(key: &str, run: &Run<'_>) -> Vec<usize> {
    let value = run.text.as_str();
    let b = value.as_bytes();
    let Some(&ch) = key.as_bytes().first() else {
        return Vec::new();
    };
    if crate::tables::WRITER_INLINE_TRIGGERS
        .get(usize::from(ch))
        .copied()
        .unwrap_or(0)
        == 0
    {
        return Vec::new();
    }
    let mark = key.get(1..).filter(|m| !m.is_empty());
    let mut offsets = Vec::new();
    for (at, &c) in b.iter().enumerate() {
        if c != ch
            || mark.is_some_and(|mark| {
                let rest = value.get(at + 1..).unwrap_or("");
                !(rest.starts_with(mark)
                    || (rest.is_empty()
                        && run
                            .follow
                            .is_some_and(|f| mark.starts_with(f) && mark.len() == f.len_utf8())))
            })
        {
            continue;
        }
        let opens = if grammar::BARE.has(ch) {
            run.can_open(at, ch)
        } else if ch == byte::LBRACE && mark.is_some() {
            // Every brace before the mark is a potential opener, one after a brace included.
            true
        } else {
            before(b, at, 1) != Some(ch)
        };
        if opens {
            offsets.push(at);
        }
    }
    offsets
}

/// C2-I-047, C2-I-049: a delimiter whose neighbors let it open, by the
/// characters written around it.
impl Run<'_> {
    fn can_open(&self, at: usize, byte: u8) -> bool {
        let value = self.text.as_str();
        let ch = char::from(byte);
        let side = |edge: Edge| match edge {
            Edge::Line => None,
            Edge::Markup => Some('!'),
            Edge::Name(last) => Some(last),
            Edge::Backslash => Some('\\'),
            Edge::Space => Some(' '),
        };
        let before = value
            .get(..at)
            .and_then(|r| r.chars().next_back())
            .or_else(|| side(self.before));
        let after = value
            .get(at + 1..)
            .and_then(|r| r.chars().next())
            .or_else(|| side(self.after));
        before != Some(ch) && after != Some(ch) && grammar::can_open(before, after)
    }
}
