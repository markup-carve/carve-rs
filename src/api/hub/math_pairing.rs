//! Dollar math paired as the carve-js construct pairs it (carve#7155).
//! comrak pairs dollar runs the way code spans pair backticks, so a run of
//! three opens nothing and a closer inside a code span still closes. Where a
//! paragraph or heading reads other spans than the carve-js construct, the
//! document is read again with math off and each span in place: a code span
//! of the same length and lines, which comrak reads as one inline unit with
//! punctuation on both edges, as a dollar has. Every offset stays valid.

use super::dollar_math::{self, Formula, LeafText};
use comrak::nodes::{Node, NodeMath, NodeValue};
use comrak::{Arena, Options};

/// A math span of the reread, as document offsets, with the range of its block.
struct Span {
    start: usize,
    end: usize,
    math: NodeMath,
    block: (usize, usize),
}

/// The tree of `text` with the carve-js dollar spans, or `None` when comrak
/// already reads them.
pub(super) fn reread<'a>(
    arena: &'a Arena<'a>,
    root: Node<'a>,
    text: &str,
    options: &Options<'_>,
) -> Option<Node<'a>> {
    if !options.extension.math_dollars || !text.contains('$') {
        return None;
    }
    let mut plain = options.clone();
    plain.extension.math_dollars = false;
    plain.extension.math_code = false;
    let starts: Vec<usize> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    let mut spans = Vec::new();
    let mut kept = Vec::new();
    let mut diverged = std::collections::HashSet::new();
    for node in root.descendants() {
        if is_leaf(node)
            && let Some(found) = leaf_spans(arena, node, text, &starts, &plain, &mut kept)
        {
            spans.extend(found);
            diverged.insert(std::ptr::from_ref(node));
        }
    }
    if diverged.is_empty() {
        return None;
    }
    for node in root.descendants() {
        let NodeValue::Math(math) = &node.data.borrow().value else {
            continue;
        };
        let leaf = node.ancestors().find(|n| is_leaf(n));
        if leaf.is_some_and(|leaf| diverged.contains(&std::ptr::from_ref(leaf))) {
            continue;
        }
        let (start, end) = dollar_math::span(node, &starts)?;
        let block = node
            .ancestors()
            .find(|n| n.data.borrow().value.block())
            .and_then(|n| dollar_math::span(n, &starts))?;
        spans.push(Span {
            start,
            end,
            math: math.clone(),
            block,
        });
    }
    spans.sort_by_key(|span| span.start);
    kept.sort_unstable();
    let marked = placeholders(text, &spans, &kept)?;
    let tree = comrak::parse_document(arena, &marked, &plain);
    restore(tree, &spans, &starts)?;
    Some(tree)
}

fn is_leaf(node: Node<'_>) -> bool {
    matches!(
        node.data.borrow().value,
        NodeValue::Paragraph | NodeValue::Heading(_)
    )
}

/// The carve-js spans of `leaf` where they differ from comrak's, with the
/// container prefixes inside it added to `kept`.
fn leaf_spans<'a>(
    arena: &'a Arena<'a>,
    leaf: Node<'a>,
    text: &str,
    starts: &[usize],
    plain: &Options<'_>,
    kept: &mut Vec<(usize, usize)>,
) -> Option<Vec<Span>> {
    let block = dollar_math::span(leaf, starts)?;
    if !text.get(block.0..block.1)?.contains('$') {
        return None;
    }
    let read = LeafText::new(leaf, text, starts).filter(|read| read.text.contains('$'))?;
    let paired: Vec<_> = leaf
        .descendants()
        .filter(|node| matches!(node.data.borrow().value, NodeValue::Math(_)))
        .map(|node| read.range(node, starts))
        .collect::<Option<_>>()?;
    let same = |found: &[dollar_math::Found]| {
        found
            .iter()
            .map(|f| (f.start, f.end))
            .eq(paired.iter().copied())
    };
    // comrak's own links, autolinks and raw HTML first: agreeing with them
    // needs no math-off read.
    let first = dollar_math::hidden_by(leaf, &read.text, |node| read.range(node, starts));
    if same(&dollar_math::scan(&read.text, &first)) {
        return None;
    }
    let found = carve_js_spans(arena, &read, plain);
    if same(&found) {
        return None;
    }
    kept.extend(read.prefixes());
    let spans = found
        .into_iter()
        .filter_map(|span| {
            let Formula::Math { display, value } = span.formula else {
                return None;
            };
            Some(Span {
                start: read.to_document(span.start)?,
                end: read.to_document(span.end)?,
                math: NodeMath {
                    dollar_math: true,
                    display_math: display,
                    literal: value,
                },
                block,
            })
        })
        .collect();
    Some(spans)
}

/// A guard against superlinear rereads of a leaf: each round fixes one
/// more formula, in source order.
const ROUNDS: usize = 8;

/// The dollar spans of a leaf text as the carve-js construct reads them.
/// A formula that opens inside a link's text ends the link there, so the
/// ranges a link hides come from a math-off read of the text with the
/// formulas before them masked, one more formula per round.
fn carve_js_spans<'a>(
    arena: &'a Arena<'a>,
    read: &LeafText,
    plain: &Options<'_>,
) -> Vec<dollar_math::Found> {
    if !read.text.contains(['<', '[', ':', '@', '.']) {
        return dollar_math::scan(&read.text, &[]);
    }
    let mut found: Vec<dollar_math::Found> = Vec::new();
    for round in 0..=ROUNDS {
        let fixed = found.get(..round).unwrap_or(&found);
        let masked = mask(&read.text, fixed);
        let doc = comrak::parse_document(arena, &masked, plain);
        let hidden: Vec<_> = dollar_math::hidden(doc, &masked)
            .into_iter()
            .filter(|range| !fixed.iter().any(|f| f.start == range.start()))
            .collect();
        found = dollar_math::scan(&read.text, &hidden);
        let rest = found
            .get(round)
            .and_then(|f| read.text.get(f.end..))
            .unwrap_or_default();
        if !rest.contains(']') {
            break;
        }
    }
    found
}

/// `text` with each formula of `found` as a raw HTML tag of the same lines;
/// one that starts the text is plain letters, since a tag there could open
/// an HTML block.
fn mask(text: &str, found: &[dollar_math::Found]) -> String {
    let mut bytes = text.as_bytes().to_vec();
    for span in found {
        if !matches!(span.formula, Formula::Math { .. }) {
            continue;
        }
        unit(&mut bytes, (span.start, span.end), None, &[]);
        if span.start == 0 {
            for byte in bytes.get_mut(span.start..span.end).unwrap_or_default() {
                if *byte != b'\n' {
                    *byte = b'a';
                }
            }
        }
    }
    String::from_utf8(bytes).unwrap_or_else(|_| text.to_owned())
}

/// `text` with each span written as one inline unit of the same bytes and
/// lines, line endings and the container prefixes in `kept` as they are: a
/// raw HTML tag `<a…>`, which has punctuation on both edges as a dollar has.
/// Where a tag would be a line of its own at the start of its block, and so
/// open an HTML block, a code span whose run no other run of the block has. `None` where that run does
/// not fit or a backtick beside the span would join it.
fn placeholders(text: &str, spans: &[Span], kept: &[(usize, usize)]) -> Option<String> {
    let source = text.as_bytes();
    let mut bytes = source.to_vec();
    let mut last = 0;
    for span in spans {
        if span.start < last {
            return None;
        }
        let fence = if span.start == span.block.0 && tag_line(source, span.start, span.end) {
            if source.get(span.end) == Some(&b'`') {
                return None;
            }
            Some(fence(text, span, spans)?)
        } else {
            None
        };
        unit(&mut bytes, (span.start, span.end), fence, kept);
        last = span.end;
    }
    String::from_utf8(bytes).ok()
}

/// Whether a tag in place of `start..end` would be a line of its own, which
/// opens an HTML block at the start of a block.
fn tag_line(source: &[u8], start: usize, end: usize) -> bool {
    let inside = source.get(start..end).unwrap_or_default();
    let after = source.get(end..).unwrap_or_default();
    !inside.contains(&b'\n')
        && after
            .iter()
            .take_while(|&&b| b != b'\n')
            .all(|&b| b == b' ' || b == b'\t')
}

/// Writes `range` of `bytes` as one inline unit: a code span with a `fence`
/// run, else a raw HTML tag; line endings and the `kept` ranges stay.
fn unit(bytes: &mut [u8], range: (usize, usize), fence: Option<usize>, kept: &[(usize, usize)]) {
    let (start, end) = range;
    let Some(slice) = bytes.get_mut(start..end) else {
        return;
    };
    let last = slice.len().saturating_sub(1);
    for (offset, byte) in slice.iter_mut().enumerate() {
        let edge = match fence {
            Some(fence) => (offset < fence || offset + fence > last).then_some(b'`'),
            None if offset == 0 => Some(b'<'),
            None => (offset == last).then_some(b'>'),
        };
        let at = start + offset;
        if let Some(edge) = edge {
            *byte = edge;
        } else if *byte != b'\n' && within(kept, at, |&(s, e)| (s, e)).is_none() {
            *byte = b'a';
        }
    }
}

/// The range of `ranges`, sorted and apart, that holds `at`.
fn within<T>(
    ranges: &[T],
    at: usize,
    range: impl Fn(&T) -> (usize, usize),
) -> Option<(usize, usize)> {
    let index = ranges.partition_point(|r| range(r).0 <= at);
    let found = range(ranges.get(index.checked_sub(1)?)?);
    (at < found.1).then_some(found)
}

/// The shortest backtick run that fits `span` and that no run of its block
/// outside the spans has, so that no other run closes the placeholder.
fn fence(text: &str, span: &Span, spans: &[Span]) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut taken = Vec::new();
    let mut at = span.block.0;
    while let Some(&byte) = bytes.get(at).filter(|_| at < span.block.1) {
        if let Some((_, end)) = within(spans, at, |s| (s.start, s.end)) {
            at = end;
        } else if byte == b'\\' {
            at += 2;
        } else if byte == b'`' {
            let run = bytes
                .get(at..)
                .unwrap_or_default()
                .iter()
                .take_while(|&&b| b == b'`')
                .count();
            taken.push(run);
            at += run;
        } else {
            at += 1;
        }
    }
    (1..=(span.end - span.start - 1) / 2).find(|length| !taken.contains(length))
}

/// Turns each placeholder code span of `tree` back into its math node.
fn restore(tree: Node<'_>, spans: &[Span], starts: &[usize]) -> Option<()> {
    let mut restored = 0;
    for node in tree.descendants() {
        if !matches!(
            node.data.borrow().value,
            NodeValue::Code(_) | NodeValue::HtmlInline(_)
        ) {
            continue;
        }
        let Some((start, end)) = dollar_math::span(node, starts) else {
            continue;
        };
        let Some(span) = spans
            .binary_search_by_key(&start, |span| span.start)
            .ok()
            .and_then(|index| spans.get(index))
        else {
            continue;
        };
        if span.end == end {
            node.data.borrow_mut().value = NodeValue::Math(span.math.clone());
            restored += 1;
        }
    }
    (restored == spans.len()).then_some(())
}
