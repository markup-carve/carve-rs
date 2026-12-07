//! C2-W-088: the kind of a reported opener, and every potential opener of that
//! kind in the leaf block that holds it. Adjacent text nodes are read as one
//! run of text, as the parser reads them.

use super::blocks::uses_hard_break_opener;
use super::node::{N, children, has, id, is_break, is_inline_parent, outer_text, s, text};
use super::state::Writer;
use crate::ast::NodeKind;
use crate::hash::AddrMap;
use crate::view::Arr;
use crate::write::node::kind;

/// What stands on either side of a run of text.
#[derive(Clone, Copy, PartialEq)]
enum Edge {
    /// A line start or end: a block edge or a break.
    Line,
    /// The markup of another inline node.
    Markup,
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
        if b.get(at) != Some(&b'-')
            || before(b, at, 1) == Some(b'-')
            || b.get(at + 1) == Some(&b'-')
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
        if ch == b'{' {
            return Some(brace_key(run, at));
        }
        if ch == b'-'
            && (before(b, at, 1) == Some(b'-')
                || (at == 0 && run.after_dash)
                || run.beside_dash(at))
        {
            return Some("--".into());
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
        if mark == b'{' && brace_key(run, offset) != "{" {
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
            && run.text.as_bytes().first() == Some(&b'{')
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
        let after_dash = prev.is_some_and(is_dash);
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
            run.before_dash = is_dash(node);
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
            *edge = Edge::Markup;
        }
    }
}

/// The first character a node is written with, where its form does not change it.
fn opening_char(node: N<'_>) -> Option<char> {
    match kind(node) {
        NodeKind::Underline
        | NodeKind::Strike
        | NodeKind::Highlight
        | NodeKind::Superscript
        | NodeKind::Subscript
        | NodeKind::Insert
        | NodeKind::Delete => Some('{'),
        NodeKind::Span | NodeKind::Link | NodeKind::FootnoteRef => Some('['),
        NodeKind::Code => Some('`'),
        _ => None,
    }
}

/// The first character of the closer of a node, the same in its bare and braced forms.
fn closing_char(node: N<'_>) -> Option<char> {
    Some(match kind(node) {
        NodeKind::Emphasis => '/',
        NodeKind::Strong => '*',
        NodeKind::Underline => '_',
        NodeKind::Strike => '~',
        NodeKind::Highlight => '=',
        NodeKind::Superscript => '^',
        NodeKind::Subscript => ',',
        NodeKind::Insert => '+',
        NodeKind::Delete => '-',
        NodeKind::Span | NodeKind::Link | NodeKind::InlineFootnote => ']',
        _ => return None,
    })
}

fn is_dash(node: N<'_>) -> bool {
    kind(node) == NodeKind::SmartPunctuation
        && s(node, "source").is_some_and(|src| !src.is_empty() && src.bytes().all(|b| b == b'-'))
}

/// The shape of a line opener: its first character, or `0` and the delimiter
/// for an ordered marker.
fn line_shape(value: &str) -> String {
    let end = alphanumeric_prefix(value);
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
        Some(&m) if braced_mark(m) => Some(char::from(m)),
        Some(_) => None,
        None => run.follow,
    };
    mark.map_or_else(|| "{".into(), |mark| format!("{{{mark}"))
}

fn braced_mark(m: u8) -> bool {
    m == b'#'
        || m == b'%'
        || crate::tables::WRITER_BRACED_CLOSER_MARKS
            .as_bytes()
            .contains(&m)
}

fn before(b: &[u8], at: usize, k: usize) -> Option<u8> {
    at.checked_sub(k).and_then(|i| b.get(i)).copied()
}

fn alphanumeric_prefix(value: &str) -> usize {
    value.bytes().take_while(u8::is_ascii_alphanumeric).count()
}

fn run_offsets(key: &str, run: &Run<'_>) -> Vec<usize> {
    if key.starts_with('L') {
        return line_offsets(key, run);
    }
    if key == "--" {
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
        let at = alphanumeric_prefix(value);
        return value
            .as_bytes()
            .get(at)
            .filter(|&&b| {
                crate::tables::WRITER_ORDERED_DELIMITERS
                    .as_bytes()
                    .contains(&b)
            })
            .map_or_else(Vec::new, |_| vec![at]);
    }
    if value.as_bytes().first().is_none_or(|&b| {
        crate::tables::WRITER_LINE_TRIGGERS
            .get(usize::from(b))
            .copied()
            .unwrap_or(0)
            == 0
    }) {
        return Vec::new();
    }
    vec![usize::from(value.starts_with("--"))]
}

fn dash_offsets(run: &Run<'_>) -> Vec<usize> {
    let b = run.text.as_bytes();
    // C2-W-088: a single hyphen is no potential opener of this kind, unless a dash node beside it extends it.
    (0..b.len())
        .filter(|&at| {
            (b.get(at) == Some(&b'-')
                && before(b, at, 1) == Some(b'-')
                && before(b, at, 2) != Some(b'-'))
                || (at == 0 && run.after_dash && b.get(at) == Some(&b'-'))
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
        let opens = if ch == b'/' || ch == b'*' {
            can_open(run, at)
        } else if ch == b'{' && mark.is_some() {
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
fn can_open(run: &Run<'_>, at: usize) -> bool {
    let value = run.text.as_str();
    let Some(&byte) = value.as_bytes().get(at) else {
        return false;
    };
    let ch = char::from(byte);
    let side = |edge: Edge| match edge {
        Edge::Line => None,
        Edge::Markup => Some('!'),
        Edge::Backslash => Some('\\'),
        Edge::Space => Some(' '),
    };
    let before = value
        .get(..at)
        .and_then(|r| r.chars().next_back())
        .or_else(|| side(run.before));
    let after = value
        .get(at + 1..)
        .and_then(|r| r.chars().next())
        .or_else(|| side(run.after));
    if before == Some(ch) || after == Some(ch) {
        return false;
    }
    !before.is_some_and(crate::chars::is_word)
        && after.is_some_and(|c| !matches!(c, ' ' | '\t' | '\n' | '\u{a0}'))
}
