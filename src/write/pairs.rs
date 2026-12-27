//! C2-W-146: find lint pairs in the text runs the writer spells.
use super::node::{N, children, for_each_slot, id, is_inline_parent, outer_text, s, text};
use super::state::Writer;
use super::{attrs, smart};
use crate::ast::{ExtensionForm, NodeKind};
use crate::lint::data_rules::writer::Round;
use crate::pair_marks::{PairRule, scan_from};
use crate::view::Arr;
use crate::write::grammar::PAIR_MARKS;
use crate::write::grammar::{byte, ch};
use crate::write::node::kind;

#[derive(Clone, Copy, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(super) struct TextOffset(pub usize);

type Place<'t> = Option<(N<'t>, TextOffset)>;

fn spell<'t>(w: &Writer<'t>, node: N<'t>, source: &mut Vec<u8>, places: &mut Vec<Place<'t>>) {
    let value = text(node);
    let escapes = w.escapes_of(node);
    let bytes = value.as_bytes();
    let mut next_escape = 0;
    for (at, &ch) in bytes.iter().enumerate() {
        let next = bytes.get(at + 1).copied();
        let doubled =
            ch == b'\\' && next.is_none_or(|n| n == b' ' || n == b'\n' || n.is_ascii_punctuation());
        let asked = escapes.get(next_escape) == Some(&at);
        if asked {
            next_escape += 1;
        }
        if asked || doubled {
            source.push(b'\\');
            places.push(None);
        }
        source.push(ch);
        places.push(Some((node, TextOffset(at))));
    }
}

fn edged_source(run: &str, before: Option<char>, after: Option<char>) -> std::borrow::Cow<'_, str> {
    if before.is_none() && after.is_none() {
        return std::borrow::Cow::Borrowed(run);
    }
    let mut edged = String::with_capacity(run.len() + 8);
    edged.extend(before);
    edged.push_str(run);
    edged.extend(after);
    std::borrow::Cow::Owned(edged)
}

fn check<'t>(
    run: &mut Run<'t>,
    before: Option<char>,
    after: Option<char>,
    found: &mut Vec<(N<'t>, TextOffset)>,
) {
    let Ok(run_source) = std::str::from_utf8(&run.source) else {
        return;
    };
    let edged = edged_source(run_source, before, after);
    let source = edged.as_ref();
    let shift = before.map_or(0, char::len_utf8);
    for rule in PairRule::ALL {
        let ranges = scan_from(source, rule, shift);
        let dynamic = run.batch && rule.rescan(source, &ranges);
        if dynamic {
            run.singles.push(SingleRun {
                rule,
                source: source.to_owned(),
                shift,
                places: run.places.clone(),
            });
        }
        let width = rule.mark().len();
        for &(start, end) in &ranges {
            if end <= shift + run_source.len() {
                found.extend(run.marks(start - shift, width));
            }
        }
        if !run.batch || dynamic {
            continue;
        }
        if rule.doubled_transition(source, &ranges) {
            doubles::Doubled::new(source, rule).schedule(shift, &run.places, &mut run.later);
            continue;
        }
        for (start, end) in ranges {
            if end <= shift + run_source.len() {
                let closer = run.marks(end - shift - width, width).next();
                for (i, at) in
                    crate::pair_marks::shared_openers(source, rule, start, end).enumerate()
                {
                    let places = run
                        .places
                        .get(at - shift..at - shift + width)
                        .unwrap_or_default();
                    run.later
                        .extend(places.iter().flatten().map(|&place| Scheduled {
                            round: Round(i + 2),
                            place,
                            closer,
                        }));
                }
            }
        }
    }
}

/// Whether a byte can start one of the marks of [`PairRule::ALL`]; a run without one holds no pair.
fn is_mark_byte(b: u8) -> bool {
    PAIR_MARKS.has(b)
}

/// The JSON tree can skip the entire group walk if none of its text can
/// trigger a pair, caption or text-start request.
pub(super) fn marked_text(value: &str) -> bool {
    value.bytes().enumerate().any(|(at, b)| {
        is_mark_byte(b) || b == byte::CAPTION || (TEXT_STARTS.has(b) && text_start(value, at, b))
    })
}

pub(super) struct Scheduled<'t> {
    pub round: Round,
    pub place: (N<'t>, TextOffset),
    pub closer: Place<'t>,
}

#[derive(Clone, Copy)]
pub(super) enum Spelling {
    Stored,
    Children,
}

/// What the texts of a group can ask of the lint pass.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Warning {
    #[default]
    Never,
    /// A text holds a brace, so an escape of a later round can change an attribute block.
    WithLaterRounds,
    Possible,
}

#[derive(Default)]
struct Run<'t> {
    warning: Warning,
    /// [`holds_fence`] of the lines of the group.
    fences: std::cell::OnceCell<bool>,
    has_loss: bool,
    fallbacks: crate::hash::AddrSet<usize>,
    spellings: std::collections::VecDeque<Spelling>,
    titles: std::collections::VecDeque<Spelling>,
    batch: bool,
    later: Vec<Scheduled<'t>>,
    singles: Vec<SingleRun<'t>>,
    source: Vec<u8>,
    places: Vec<Place<'t>>,
}

impl<'t> Run<'t> {
    fn record_title(&mut self, node: N<'_>, fallback: bool) {
        use super::node::{list, plain_text, title};
        let writable = match kind(node) {
            NodeKind::CodeBlock if title(node).is_some_and(emitted_code_title) => true,
            NodeKind::BlockExtension if !fallback => {
                let Some(source) = node
                    .get("source")
                    .filter(|&src| source_form(src) == Some(ExtensionForm::Fence))
                else {
                    return;
                };
                let Some(value) = s(source, "title") else {
                    return;
                };
                list(node, "fallback")
                    .and_then(Arr::single)
                    .filter(|code| kind(*code) == NodeKind::CodeBlock)
                    .and_then(title)
                    .is_some_and(|kids| plain_text(kids) == value)
            }
            _ => return,
        };
        self.titles.push_back(if writable {
            Spelling::Children
        } else {
            Spelling::Stored
        });
        if writable && title(node).is_none_or(title_marks) {
            self.warning = Warning::Possible;
        }
    }

    fn stored_extension(&mut self, w: &Writer<'_>, node: N<'_>) -> bool {
        let host = kind(node);
        if host == NodeKind::BlockExtension && w.sp.lost.contains(id(node)) {
            self.has_loss = true;
        }
        // Core divs and leaves retain their slot even if an unspellable
        // field was dropped. Only lost extension wrappers are replaced.
        let replaced = matches!(host, NodeKind::BlockExtension | NodeKind::InlineExtension)
            && w.sp.lost.contains(id(node));
        if !alignment_slot(node) || replaced {
            return false;
        }
        let fixed = fixed_inline(node) || host == NodeKind::BlockExtension;
        self.spellings.push_back(if fixed {
            Spelling::Stored
        } else {
            Spelling::Children
        });
        fixed && host == NodeKind::InlineExtension
    }

    fn marks(&self, at: usize, width: usize) -> impl Iterator<Item = (N<'t>, TextOffset)> + '_ {
        self.places
            .get(at..at + width)
            .unwrap_or_default()
            .iter()
            .flatten()
            .copied()
    }
}

/// The first and last spelling characters that can affect a text run's bare-pair scan.
fn pair_boundary(node: N<'_>) -> (Option<char>, Option<char>) {
    match kind(node) {
        NodeKind::Autolink => (
            Some(ch::ANGLE),
            Some(if attrs::plain_block(node).is_empty() {
                ch::ANGLE_END
            } else {
                ch::RBRACE
            }),
        ),
        NodeKind::Xref => (Some(ch::ANGLE), Some(ch::ANGLE_END)),
        NodeKind::Image => (Some(char::from(byte::IMAGE)), None),
        NodeKind::LiteralInline => (Some(ch::LITERAL), None),
        NodeKind::SmartPunctuation => (
            smart::source(node).chars().next(),
            smart::source(node).chars().next_back(),
        ),
        NodeKind::CitationGroup => (
            s(node, "raw").and_then(|raw| raw.chars().next()),
            if attrs::plain_block(node).is_empty() {
                s(node, "raw").and_then(|raw| raw.chars().next_back())
            } else {
                Some(ch::RBRACE)
            },
        ),
        _ => (None, None),
    }
}

fn flattened(w: &Writer<'_>, node: N<'_>) -> bool {
    super::check::has_no_spelling(w, node)
        || (kind(node) == NodeKind::InlineExtension && w.sp.lost.contains(id(node)))
}

// Lost inline forms write their content directly into the surrounding run.
fn append_content<'t>(w: &mut Writer<'t>, content: Arr<'t>, out: &mut Vec<N<'t>>) {
    let flat = super::check::with_lost_content(w, &content.iter().collect::<Vec<_>>());
    for node in flat {
        if kind(node) == NodeKind::InlineExtension && w.sp.lost.contains(id(node)) {
            let kids = super::node::list(node, "fallback").unwrap_or_else(|| children(node));
            append_content(w, kids, out);
        } else {
            out.push(node);
        }
    }
}

/// Test the text runs of one inline content.
fn check_content<'t>(
    w: &mut Writer<'t>,
    content: Arr<'t>,
    run: &mut Run<'t>,
    found: &mut Vec<(N<'t>, TextOffset)>,
) {
    if !w.sp.lost.is_empty() && content.iter().any(|c| flattened(w, c)) {
        let mut flat = Vec::new();
        append_content(w, content, &mut flat);
        run.has_loss = true;
        check_runs(w, flat.iter().copied(), run, found);
    } else {
        check_runs(w, content.iter(), run, found);
    }
}

fn check_runs<'t>(
    w: &Writer<'t>,
    content: impl Iterator<Item = N<'t>> + Clone,
    run: &mut Run<'t>,
    found: &mut Vec<(N<'t>, TextOffset)>,
) {
    if !content
        .clone()
        .any(|c| kind(c) == NodeKind::Text && text(c).bytes().any(is_mark_byte))
    {
        return;
    }
    // A long literal run next to a marked sibling needs no spelling
    // or per-byte position vector. Keep only the boundary characters.
    let mut before = None;
    let mut rest = content;
    loop {
        let start = rest.clone();
        let mut count = 0;
        let mut marked = false;
        let mut boundary = None;
        for child in rest.by_ref() {
            match kind(child) {
                NodeKind::Text => marked = marked || text(child).bytes().any(is_mark_byte),
                NodeKind::SoftBreak => {}
                _ => {
                    boundary = Some(pair_boundary(child));
                    break;
                }
            }
            count += 1;
        }
        if marked {
            run.source.clear();
            run.places.clear();
            for child in start.take(count) {
                if kind(child) == NodeKind::Text {
                    spell(w, child, &mut run.source, &mut run.places);
                } else {
                    run.source.push(b'\n');
                    run.places.push(None);
                }
            }
            check(run, before, boundary.and_then(|(first, _)| first), found);
        }
        let Some((_, last)) = boundary else { break };
        before = last;
    }
}

// Cheap necessary conditions of the line and text-run rules. An adjacent
// node can supply a missing neighbor at either edge. A slash in a URL
// cannot open emphasis, and a colon needs a fence with a nonspace suffix.
const TEXT_STARTS: crate::chars::ByteSet = crate::chars::ByteSet::new(b"<{|/*~:", b"", None);

fn text_start(value: &str, at: usize, b: u8) -> bool {
    match b {
        b'<' => value
            .as_bytes()
            .get(at + 1)
            .is_none_or(|b| b.is_ascii_alphabetic() || *b == b'/'),
        b'~' => match value.as_bytes().get(at + 1) {
            None | Some(b'{') => true,
            Some(b'~') => starts_line(value, at),
            Some(_) => false,
        },
        b'{' => starts_line(value, at) || behind_mark(value, at),
        b'|' => starts_line(value, at),
        b'/' | b'*' => delimiter_start(value, at),
        b':' => {
            if at > 0 && value.as_bytes().get(at - 1) == Some(&b':') {
                return false;
            }
            let tail = value.as_bytes().get(at..).unwrap_or_default();
            match tail {
                [b':'] | [b':', b':'] | [b':', b':', b':'] => true,
                [b':', b':', b':', next, ..] => {
                    !matches!(next, b' ' | b'\t') && starts_line(value, at)
                }
                _ => false,
            }
        }
        _ => false,
    }
}

/// Whether only blanks and quote marks stand before `at` in its line. The start of a text counts: what stands
/// before it is another node.
fn starts_line(value: &str, at: usize) -> bool {
    value
        .as_bytes()
        .get(..at)
        .and_then(|s| s.iter().rfind(|b| !matches!(b, b' ' | b'\t' | b'>')))
        .is_none_or(|b| matches!(b, b'\n' | b'\r'))
}

fn behind_mark(value: &str, at: usize) -> bool {
    at.checked_sub(1)
        .and_then(|before| value.as_bytes().get(before))
        .is_some_and(|b| matches!(b, b'*' | b'/' | b'_' | b'~' | b'='))
}

fn delimiter_start(value: &str, at: usize) -> bool {
    let next = value.as_bytes().get(at + 1);
    if next == Some(&b'{') {
        return true;
    }
    if next.is_some_and(|b| !b.is_ascii_alphanumeric() && *b != b'_') {
        return false;
    }
    value
        .get(..at)
        .and_then(|s| s.chars().next_back())
        .is_none_or(|c| c.is_whitespace() || matches!(c, '(' | '[' | '{'))
}

fn warning(w: &Writer<'_>, node: N<'_>, run: &Run<'_>) -> Warning {
    let value = text(node);
    let possible = value.bytes().enumerate().any(|(at, b)| {
        TEXT_STARTS.has(b)
            && text_start(value, at, b)
            && w.escapes_of(node).binary_search(&at).is_err()
            && (b != b':' || *run.fences.get_or_init(|| holds_fence(&w.lines)))
    });
    if possible {
        Warning::Possible
    } else if run.batch && holds_brace(w, node) {
        Warning::WithLaterRounds
    } else {
        Warning::Never
    }
}

/// Whether an unescaped brace stands in the text.
fn holds_brace(w: &Writer<'_>, node: N<'_>) -> bool {
    text(node)
        .match_indices(ch::LBRACE)
        .any(|(at, _)| w.escapes_of(node).binary_search(&at).is_err())
}

/// Whether a line holds a colon run that can stand for a fence.
fn holds_fence(lines: &[String]) -> bool {
    lines.iter().any(|line| line.contains(":::"))
}

pub(super) fn source_form(source: N<'_>) -> Option<ExtensionForm> {
    match source {
        N::Source(source) => Some(source.form),
        N::Json(_) | N::Imp(_) => ExtensionForm::from_name(s(source, "form")?),
        _ => None,
    }
}

// A stored block may read back as the extension or its core form.
// Record ordinary core nodes too, so both traversals consume one slot.
pub(super) fn alignment_slot(node: N<'_>) -> bool {
    match kind(node) {
        NodeKind::Div | NodeKind::LeafExtension | NodeKind::InlineExtension => true,
        NodeKind::BlockExtension => matches!(
            node.get("source").and_then(source_form),
            Some(ExtensionForm::Div | ExtensionForm::Leaf)
        ),
        _ => false,
    }
}

// Structural slots such as image descriptions and short captions have
// no source spelling. Only the slots the writer emits supply positions.
enum WrittenSlot {
    Content,
    Children,
    Caption,
    Fallback,
}

impl WrittenSlot {
    fn from_path(path: &str) -> Option<Self> {
        match path {
            "children" => Some(Self::Children),
            "caption" => Some(Self::Caption),
            "fallback" => Some(Self::Fallback),
            "title" | "pairs" | "base" | "annotation" => Some(Self::Content),
            _ => None,
        }
    }

    fn included(self, host: NodeKind, fallback: bool, stored: bool) -> bool {
        match self {
            Self::Caption => true,
            Self::Fallback => fallback,
            Self::Children => !stored && !fallback && host != NodeKind::Include,
            Self::Content => !stored && !fallback,
        }
    }
}

// Only titles accepted by code_title and opener_tail appear in readback.
// A loss on one inline part alone does not omit the flattened title.
fn emitted_code_title(kids: Arr<'_>) -> bool {
    let mut emitted = true;
    super::node::plain_parts(kids, &mut |_, part| {
        emitted &=
            memchr::memchr2(super::grammar::CODE_FENCE.mark, b'\n', part.as_bytes()).is_none();
    });
    emitted
}

/// Whether a code title holds a byte that the lint pass can ask to escape.
fn title_marks(kids: Arr<'_>) -> bool {
    let mut marked = false;
    super::node::plain_parts(kids, &mut |_, part| {
        marked |= part.bytes().any(|b| is_mark_byte(b) || TEXT_STARTS.has(b));
    });
    marked
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Projection {
    Nodes,
    PlainTitle,
}

// C2-A-162 and C2-X-023: include results and the inactive alternative
// of an extension do not contribute positions to the written source.
pub(super) fn written_slots<'t>(
    node: N<'t>,
    fallback: bool,
    mut visit: impl FnMut(Arr<'t>, Projection),
) {
    let host = kind(node);
    if !fallback
        && host == NodeKind::BlockExtension
        && let Some(source) = node.get("source")
        && source_form(source) == Some(ExtensionForm::Fence)
    {
        fence_slots(node, source, visit);
        return;
    }
    let stored = host == NodeKind::BlockExtension && !fallback && alignment_slot(node);
    for_each_slot(node, true, &mut |kids, path, _| {
        if WrittenSlot::from_path(path).is_some_and(|slot| slot.included(host, fallback, stored)) {
            let projection = if host == NodeKind::CodeBlock && path == "title" {
                if !emitted_code_title(kids) {
                    return;
                }
                Projection::PlainTitle
            } else {
                Projection::Nodes
            };
            visit(kids, projection);
        }
    });
}

// A stored fence writes no fallback body. Only its matching title
// and the caption selected by the block writer can supply text marks.
fn fence_slots<'t>(node: N<'t>, source: N<'t>, mut visit: impl FnMut(Arr<'t>, Projection)) {
    use super::node::{caption, list, plain_text};
    if let Some(code) = list(node, "fallback").and_then(Arr::single)
        && kind(code) == NodeKind::CodeBlock
    {
        for_each_slot(code, true, &mut |kids, slot, _| {
            let written = match slot {
                "title" => s(source, "title").is_some_and(|value| plain_text(kids) == value),
                "caption" => caption(node).is_none(),
                _ => false,
            };
            if written {
                visit(
                    kids,
                    if slot == "title" {
                        Projection::PlainTitle
                    } else {
                        Projection::Nodes
                    },
                );
            }
        });
    }
    for_each_slot(node, true, &mut |kids, slot, _| {
        if slot == "caption" {
            visit(kids, Projection::Nodes);
        }
    });
}

// A source-form inline extension writes its stored body verbatim. It
// may have completely different punctuation than its rendered label.
pub(super) fn fixed_inline(node: N<'_>) -> bool {
    kind(node) == NodeKind::InlineExtension
        && node.get("source").is_some()
        && s(node, "name").is_some_and(|name| name.contains('.'))
}

fn uses_fallback(w: &Writer<'_>, node: N<'_>) -> bool {
    matches!(
        kind(node),
        NodeKind::InlineExtension | NodeKind::BlockExtension
    ) && node.get("fallback").is_some()
        && w.sp.lost.contains(id(node))
}

fn walk<'t>(
    w: &mut Writer<'t>,
    node: N<'t>,
    run: &mut Run<'t>,
    found: &mut Vec<(N<'t>, TextOffset)>,
    carets: &mut Vec<N<'t>>,
    in_caption: bool,
) {
    let host = kind(node);
    if host == NodeKind::Text {
        if run.warning != Warning::Possible {
            run.warning = run.warning.max(warning(w, node, run));
        }
        return;
    }
    let fallback = uses_fallback(w, node);
    if run.stored_extension(w, node) {
        return;
    }
    run.record_title(node, fallback);
    let in_caption = in_caption || host == NodeKind::Caption;
    super::carets::caret_lines(node, carets, in_caption);
    if is_inline_parent(node) && !flattened(w, node) {
        check_content(w, children(node), run, found);
    }
    if let Some(title) = outer_text(node).0 {
        check_content(w, title, run, found);
    }
    if fallback {
        run.fallbacks.insert(id(node));
    }
    written_slots(node, fallback, |kids, projection| {
        // Only the complete quoted spelling determines a fence title's
        // boundaries. A nested inline is not a separate text run.
        if projection == Projection::PlainTitle {
            return;
        }
        for child in kids {
            walk(w, child, run, found, carets, in_caption);
        }
    });
}

/// Whether a text node below `value` can ask for an escape.
pub(super) fn json_has_mark_text(value: &serde_json::Value) -> bool {
    crate::view::json_any_text(value, &marked_text)
}

#[derive(Default)]
pub(super) struct Requests<'t> {
    pub asked: Vec<(N<'t>, TextOffset)>,
    pub later: Vec<Scheduled<'t>>,
    pub(super) singles: Vec<SingleRun<'t>>,
    pub possible: bool,
    pub has_loss: bool,
    pub fallbacks: crate::hash::AddrSet<usize>,
    pub spellings: std::collections::VecDeque<Spelling>,
    pub titles: std::collections::VecDeque<Spelling>,
}

// A parsed table has many structural slots. When none of its text can
// request escapes, skip building pair runs and recording every slot.
// Other groups check their text as part of the ordinary run walk.
fn has_mark_text(group: Arr<'_>) -> bool {
    let Arr::Nodes(nodes) = group else {
        return true;
    };
    for node in nodes {
        if let crate::ast::Node::Text(part) = node {
            if marked_text(part.value) {
                return true;
            }
            continue;
        }
        let mut hit = false;
        for_each_slot(N::Node(node), false, &mut |kids, _, _| {
            hit = hit || has_mark_text(kids);
        });
        if hit {
            return true;
        }
    }
    false
}

pub(super) fn requests<'t>(w: &mut Writer<'t>, group: Arr<'t>, batch: bool) -> Requests<'t> {
    if w.no_mark_text
        || (group.single().is_some_and(|n| kind(n) == NodeKind::Table) && !has_mark_text(group))
    {
        return Requests::default();
    }
    let mut found = Vec::new();
    let mut run = Run {
        batch,
        ..Run::default()
    };
    let mut carets = Vec::new();
    for node in group {
        walk(w, node, &mut run, &mut found, &mut carets, false);
    }
    found.extend(carets.into_iter().map(|node| (node, TextOffset(0))));
    let possible = match run.warning {
        Warning::Never => false,
        Warning::WithLaterRounds => !run.later.is_empty() || !run.singles.is_empty(),
        Warning::Possible => true,
    };
    Requests {
        asked: found,
        later: run.later,
        singles: run.singles,
        possible,
        has_loss: run.has_loss,
        fallbacks: run.fallbacks,
        spellings: run.spellings,
        titles: run.titles,
    }
}

mod doubles;
mod intervals;
mod singles;
use singles::SingleRun;

/// Merge the ordered requests for each text node with escapes already found by repair.
pub(super) fn apply(w: &mut Writer<'_>, asked: &[(N<'_>, TextOffset)]) {
    for group in asked.chunk_by(|left, right| id(left.0) == id(right.0)) {
        let Some((node, _)) = group.first() else {
            continue;
        };
        let node_id = id(node);
        let old = w.sp.escapes.remove(&node_id).unwrap_or_default();
        let mut merged = Vec::with_capacity(old.len() + group.len());
        let mut before = old.into_iter().peekable();
        for (_, TextOffset(at)) in group {
            while before.peek().is_some_and(|earlier| earlier < at) {
                merged.extend(before.next());
            }
            if before.peek() == Some(at) {
                before.next();
            }
            merged.push(*at);
        }
        merged.extend(before);
        w.sp.escapes.insert(node_id, merged);
    }
}
