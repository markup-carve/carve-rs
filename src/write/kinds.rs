//! C2-W-088: the kind of a reported opener, and every potential opener of that
//! kind in the leaf block that holds it. Adjacent text nodes are read as one
//! run of text, as the parser reads them.

use super::hard_break_div::uses_hard_break_opener;
use super::inline::NO_HOSTS;
use super::node::{N, children, has, id, is_break, is_inline_parent, outer_text, s, text};
use super::note_pairs::writes_fallback;
use super::state::Writer;
use crate::ast::NodeKind;
use crate::chars::is_word;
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
    /// A bare name that ends in this character, which stands in the line of the text behind it (C2-I-047).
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
}

impl<'t> KindBlocks<'t> {
    /// The text runs of each leaf block of `group`.
    pub fn new(w: &Writer<'_>, group: Arr<'t>) -> Self {
        let mut blocks = Self {
            blocks: Vec::new(),
            owners: AddrMap::default(),
            references: Vec::new(),
        };
        let mut pending: Vec<(N<'t>, bool)> = group.iter().map(|n| (n, false)).collect();
        while let Some((node, bare)) = pending.pop() {
            let (title, caption) = outer_text(node);
            if let Some(title) = title {
                blocks.add(title.iter(), bare);
            }
            pending.extend(caption.map(|n| (n, bare)));
            if is_inline_parent(node) {
                blocks.add(children(node).iter(), bare);
                continue;
            }
            // C2-W-080: below a hard-break opener and in a line block a hard break is the bare line ending.
            let bare = bare
                || kind(node) == NodeKind::LineBlock
                || (kind(node) == NodeKind::Div && uses_hard_break_opener(w, node));
            pending.extend(children(node).iter().map(|n| (n, bare)));
        }
        blocks
    }

    /// The text runs of `nodes`, the inline content of one construct inside a
    /// leaf block: markup stands on either side of it.
    pub fn content(nodes: &[N<'t>]) -> Self {
        let mut blocks = Self {
            blocks: Vec::new(),
            owners: AddrMap::default(),
            references: Vec::new(),
        };
        blocks.add(nodes.iter().copied(), false);
        blocks
    }

    /// Adds the inline content `nodes` as one block.
    fn add(&mut self, nodes: impl Iterator<Item = N<'t>> + Clone, bare_breaks: bool) {
        let mut runs = Vec::new();
        let mut place = Place::default();
        collect(nodes.clone(), &mut runs, &mut place, bare_breaks);
        if place.joined
            && let Some(last) = runs.last_mut()
        {
            last.after = Edge::Line;
        }
        for (r, run) in runs.iter().enumerate() {
            for &(n, start) in &run.nodes {
                self.owners.insert(id(n), (self.blocks.len(), r, start));
            }
        }
        self.blocks.push(runs);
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

/// What stands before the next node of a block.
#[derive(Clone, Copy)]
struct Place {
    edge: Edge,
    /// Whether the last leaf was text.
    joined: bool,
    /// The last character of the inline flow, the context of an abbreviation: an element edge does not end the flow,
    /// an atom does (C2-I-099).
    flow: Option<char>,
    /// The character written directly before the next node, the context of a mention or a tag (C2-I-090). A braced
    /// comment does not count, and markup is `None`.
    beside: Option<char>,
    /// Whether the flow character ends a mention or a tag. It takes in a word glued to it, and its edge ends the flow.
    atom: bool,
    /// Whether a name or a wrapper before does not read back. The names behind it stay markup, as the tree has a loss
    /// to report.
    lost: bool,
    /// How many nodes before wrote something. A delimiter pair does not count by itself.
    written: usize,
}

impl Default for Place {
    fn default() -> Self {
        Self {
            edge: Edge::Line,
            joined: false,
            flow: None,
            beside: None,
            atom: false,
            lost: false,
            written: 0,
        }
    }
}

impl Place {
    /// Goes on behind the text `value`.
    fn pass(&mut self, value: &str) {
        if let Some(last) = value.chars().next_back() {
            self.flow = Some(last);
            self.beside = Some(last);
            self.atom = false;
            self.written += 1;
        }
    }

    /// Goes on behind `node`, which is written as the bare `name`.
    fn pass_name(&mut self, node: N<'_>, name: &str) {
        let reads_back = self.reads_back(node, name);
        self.lost |= !reads_back;
        if !self.lost
            && let Some(end) = name.chars().next_back()
        {
            self.edge = Edge::Name(end);
        }
        self.pass(name);
        // A name that does not read back is text.
        self.atom = reads_back && kind(node) != NodeKind::Abbreviation;
    }

    /// Goes on over an edge of `node`, which writes markup.
    fn cross(&mut self, node: N<'_>) {
        self.written += usize::from(grammar::delimiter(kind(node)).is_none());
        // An abbreviation comes here for its attributes, which have no spelling.
        self.lost |= matches!(kind(node), NodeKind::Ruby | NodeKind::Abbreviation)
            || (kind(node) == NodeKind::InlineExtension && writes_fallback(node));
        if std::mem::take(&mut self.atom) {
            self.flow = None;
        }
        if is_braced_comment(node) {
            return;
        }
        if !is_element(kind(node)) {
            self.flow = None;
        }
        self.beside = None;
    }

    /// Whether `name`, the bare name of `node`, reads back as that name here: a name behind a word character is no
    /// name of its own (C2-I-090, C2-I-099).
    fn reads_back(&self, node: N<'_>, name: &str) -> bool {
        if kind(node) == NodeKind::Abbreviation {
            !self.flow.is_some_and(is_word) && name.bytes().all(|b| b.is_ascii_alphanumeric())
        } else {
            !self.beside.is_some_and(is_word) && sigil_name(name, 0) == Some(name.len())
        }
    }
}

/// Whether the edges of `kind` leave the inline flow open. A note is an element whose edges end it.
fn is_element(kind: NodeKind) -> bool {
    grammar::delimiter(kind).is_some()
        || matches!(
            kind,
            NodeKind::Span | NodeKind::Link | NodeKind::InlineExtension
        )
}

fn is_braced_comment(node: N<'_>) -> bool {
    kind(node) == NodeKind::Comment && s(node, "form") == Some("braced")
}

/// Adds the text runs of `nodes`, which stand at `place`.
fn collect<'t>(
    nodes: impl IntoIterator<Item = N<'t>>,
    runs: &mut Vec<Run<'t>>,
    place: &mut Place,
    bare_breaks: bool,
) {
    let mut prev: Option<N<'t>> = None;
    for node in nodes {
        // C2-A-175: small caps are written as their content, so no markup stands at their edges.
        if kind(node) == NodeKind::SmallCaps {
            collect(children(node), runs, place, bare_breaks);
            prev = Some(node);
            continue;
        }
        let after_dash = prev.is_some_and(grammar::is_dash);
        prev = Some(node);
        if kind(node) == NodeKind::Text {
            match runs.last_mut().filter(|_| place.joined) {
                Some(run) => {
                    run.nodes.push((node, run.text.len()));
                    run.text.push_str(text(node));
                }
                None => runs.push(Run {
                    text: text(node).to_string(),
                    nodes: vec![(node, 0)],
                    before: place.edge,
                    after: Edge::Markup,
                    after_dash,
                    before_dash: false,
                    follow: None,
                }),
            }
            place.joined = true;
            place.pass(text(node));
            continue;
        }
        let at = if is_break(Some(node)) {
            Edge::Line
        } else if kind(node) == NodeKind::NonBreakingSpace {
            Edge::Space
        } else {
            Edge::Markup
        };
        if place.joined
            && let Some(run) = runs.last_mut()
        {
            run.after = if kind(node) == NodeKind::HardBreak && !bare_breaks {
                Edge::Backslash
            } else {
                at
            };
            run.before_dash = grammar::is_dash(node);
            run.follow = opening_char(node);
        }
        place.joined = false;
        place.edge = at;
        if let Some(name) = bare_name(node) {
            place.pass_name(node, name);
            continue;
        }
        let before = *place;
        place.cross(node);
        if at == Edge::Markup {
            collect(children(node), runs, place, bare_breaks);
            close(node, runs, place, before);
        }
    }
}

/// Goes on behind the content of `node`, which stands at `before`.
fn close(node: N<'_>, runs: &mut [Run<'_>], place: &mut Place, before: Place) {
    if place.joined
        && let Some(run) = runs.last_mut()
    {
        run.after = Edge::Markup;
        run.follow = closing_char(node);
    }
    place.joined = false;
    place.edge = Edge::Markup;
    place.cross(node);
    // C2-W-117: a pair whose content writes nothing is left out.
    if place.written == before.written {
        *place = before;
    }
}

/// The name of a node that is written as that name alone. An attribute block behind an abbreviation is markup; the
/// writer leaves the attributes of a mention or a tag out (C2-I-036).
fn bare_name(node: N<'_>) -> Option<&str> {
    let field = match kind(node) {
        NodeKind::Mention => "target",
        NodeKind::Tag => "name",
        NodeKind::Abbreviation => "key",
        _ => return None,
    };
    let hosts = !NO_HOSTS.contains(&kind(node));
    if hosts && ["attrs", "lang", "dir"].iter().any(|part| has(node, part)) {
        return None;
    }
    s(node, field)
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
            Edge::Name(end) => Some(end),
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
