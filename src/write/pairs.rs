//! C2-W-146: find lint pairs in the text runs the writer spells.
use super::node::{N, children, for_each_slot, id, is_inline_parent, outer_text, s, text};
use super::state::Writer;
use super::{attrs, smart};
use crate::ast::NodeKind;
use crate::pair_marks::pairs;
use crate::view::Arr;
use crate::write::grammar::{PAIR_MARKS, PAIR_RULES};
use crate::write::grammar::{byte, ch};
use crate::write::node::kind;

type Place<'t> = Option<(N<'t>, usize)>;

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
        places.push(Some((node, at)));
    }
}

fn check<'t>(
    run: &Run<'t>,
    before: Option<char>,
    after: Option<char>,
    found: &mut Vec<(N<'t>, usize)>,
) {
    let Ok(run_source) = std::str::from_utf8(&run.source) else {
        return;
    };
    let mut edged = String::new();
    let shift = before.map_or(0, char::len_utf8);
    let source = if before.is_none() && after.is_none() {
        run_source
    } else {
        edged.reserve(shift + run_source.len() + after.map_or(0, char::len_utf8));
        if let Some(ch) = before {
            edged.push(ch);
        }
        edged.push_str(run_source);
        if let Some(ch) = after {
            edged.push(ch);
        }
        &edged
    };
    for &(mark, id) in PAIR_RULES {
        for (start, end) in pairs(source, mark, id) {
            if start < shift || end > shift + run_source.len() {
                continue;
            }
            for at in start - shift..start - shift + mark.len() {
                if let Some(Some((node, offset))) = run.places.get(at) {
                    found.push((*node, *offset));
                }
            }
        }
    }
}

/// Whether a byte can start one of the marks of [`PAIR_RULES`]; a run without one holds no pair.
pub(super) fn is_mark_byte(b: u8) -> bool {
    PAIR_MARKS.has(b)
}

/// Whether a byte can start a run that one of the rules of C2-W-146 tests, the caret of `unattached-caption` too.
pub(super) fn is_asked_byte(b: u8) -> bool {
    is_mark_byte(b) || b == byte::CAPTION
}

#[derive(Default)]
struct Run<'t> {
    source: Vec<u8>,
    places: Vec<Place<'t>>,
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

/// Test the text runs of one inline content.
fn check_content<'t>(
    w: &Writer<'t>,
    content: Arr<'t>,
    run: &mut Run<'t>,
    found: &mut Vec<(N<'t>, usize)>,
) {
    if !content
        .iter()
        .any(|c| kind(c) == NodeKind::Text && text(c).bytes().any(is_mark_byte))
    {
        return;
    }
    run.source.clear();
    run.places.clear();
    let mut before = None;
    for child in content {
        match kind(child) {
            NodeKind::Text => spell(w, child, &mut run.source, &mut run.places),
            NodeKind::SoftBreak => {
                run.source.push(b'\n');
                run.places.push(None);
            }
            _ => {
                let (first, last) = pair_boundary(child);
                check(run, before, first, found);
                run.source.clear();
                run.places.clear();
                before = last;
            }
        }
    }
    check(run, before, None, found);
}

fn walk<'t>(
    w: &Writer<'t>,
    node: N<'t>,
    run: &mut Run<'t>,
    found: &mut Vec<(N<'t>, usize)>,
    carets: &mut Vec<N<'t>>,
    in_caption: bool,
) {
    let in_caption = in_caption || kind(node) == NodeKind::Caption;
    super::carets::caret_lines(node, carets, in_caption);
    if is_inline_parent(node) {
        check_content(w, children(node), run, found);
    }
    if let Some(title) = outer_text(node).0 {
        check_content(w, title, run, found);
    }
    for_each_slot(node, true, &mut |kids, _, _| {
        for child in kids {
            walk(w, child, run, found, carets, in_caption);
        }
    });
}

/// Whether a text node below `value` holds a byte of [`is_asked_byte`]; a JSON tree without one asks for no escape.
pub(super) fn json_has_mark_text(value: &serde_json::Value) -> bool {
    crate::view::json_any_text(value, &|t| t.bytes().any(is_asked_byte))
}

pub(super) fn asked<'t>(w: &Writer<'t>, group: Arr<'t>) -> Vec<(N<'t>, usize)> {
    if w.no_mark_text {
        return Vec::new();
    }
    let mut found = Vec::new();
    let mut run = Run::default();
    let mut carets = Vec::new();
    for node in group {
        walk(w, node, &mut run, &mut found, &mut carets, false);
    }
    found.extend(carets.into_iter().map(|node| (node, 0)));
    found.retain(|(node, at)| w.escapes_of(node).binary_search(at).is_err());
    found.sort_unstable_by_key(|(node, at)| (id(node), *at));
    found.dedup_by_key(|(node, at)| (id(*node), *at));
    found
}

/// Merge the ordered requests for each text node with escapes already found by repair.
pub(super) fn apply(w: &mut Writer<'_>, asked: &[(N<'_>, usize)]) {
    for group in asked.chunk_by(|left, right| id(left.0) == id(right.0)) {
        let Some((node, _)) = group.first() else {
            continue;
        };
        let node_id = id(node);
        let old = w.sp.escapes.remove(&node_id).unwrap_or_default();
        let mut merged = Vec::with_capacity(old.len() + group.len());
        let mut before = old.into_iter().peekable();
        for (_, at) in group {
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
