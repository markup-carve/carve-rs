//! C2-W-138: the range of a dropped reserved attribute is its key and value as written.

use super::{CarrierLoss, DestinationLoss, Node};
use crate::ast::Pos;
use crate::attr::{BlockMemo, KeyPart, cell_marks, key_parts, key_parts_from};
use crate::block::shapes::link_def;
use crate::source::{Source, SourceView};
use std::cell::OnceCell;
use std::collections::HashMap;
use std::ops::Range;

/// The source of a node outside its children, where its own attributes stand.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct OwnSource {
    gaps: Vec<(u32, u32)>,
    /// The source ends with literal text, so attribute blocks stand only above it and in its opener.
    literal: bool,
}

impl OwnSource {
    /// The source of a node without children, as a link definition.
    pub(crate) fn leaf(pos: Option<&Pos>) -> Self {
        Self {
            gaps: pos.map(|pos| (pos.start_offset, pos.end_offset)).into_iter().collect(),
            literal: false,
        }
    }

    pub(crate) fn of(node: &Node<'_>) -> Self {
        let Some(span) = node.pos() else {
            return Self::default();
        };
        let mut children = Vec::new();
        child_spans(node, span, &mut children);
        children.sort_by_key(|pos| pos.start_offset);
        let mut gaps = Vec::new();
        let mut cursor = span.start_offset;
        for child in children {
            if cursor < child.start_offset {
                gaps.push((cursor, child.start_offset));
            }
            cursor = cursor.max(child.end_offset);
        }
        if cursor < span.end_offset {
            gaps.push((cursor, span.end_offset));
        }
        let literal = matches!(
            node,
            Node::CodeBlock(_) | Node::RawBlock(_) | Node::BlockExtension(_)
        );
        Self { gaps, literal }
    }
}

/// The spans of the children of `node`. The fallback of an extension with the span of its node is that node, so its
/// children count.
fn child_spans(node: &Node<'_>, span: &Pos, out: &mut Vec<Pos>) {
    let extension = matches!(node, Node::BlockExtension(_) | Node::InlineExtension(_));
    node.for_each_child(&mut |child| match child.pos() {
        Some(pos) if extension && (pos.start(), pos.end()) == (span.start(), span.end()) => {
            child_spans(child, span, out);
        }
        Some(pos) => out.push(*pos),
        None => {}
    });
}

/// The places found in one render. Every copy of a snippet node asks for the same one.
#[derive(Default)]
pub(crate) struct DroppedAttributes {
    nodes: HashMap<NodeSource, WrittenBlocks>,
}

type NodeSource = (Option<String>, (usize, usize), OwnSource);

impl DroppedAttributes {
    /// The place in `source` where the node of `loss` itself gives the key its value.
    pub(crate) fn position(&mut self, loss: &CarrierLoss, source: &Source<'_>) -> Option<Pos> {
        let node = loss.pos?;
        let view = source.render_view();
        let blocks = self.blocks(loss.file.as_ref(), node, (&loss.own, loss.is_definition), view);
        let at = blocks.find(view, node, loss)?;
        Some(source.pos(at.start, at.end))
    }

    /// The place in `source` of the value that the definition of `loss` gives `key`.
    pub(crate) fn definition_value(
        &mut self,
        loss: &DestinationLoss,
        key: &str,
        source: &Source<'_>,
    ) -> Option<Pos> {
        let node = loss.pos?;
        let view = source.render_view();
        let own = OwnSource::leaf(Some(&node));
        let at = self.blocks(loss.file.as_ref(), node, (&own, true), view).last(key)?;
        let written = view.text().get(at.clone())?;
        let (_, value) = written.split_once('=')?;
        let quoted = ['"', '\''].into_iter().find_map(|quote| value.strip_prefix(quote)?.strip_suffix(quote));
        let start = at.end - value.len() + usize::from(quoted.is_some());
        let bare = quoted.unwrap_or(value);
        Some(source.pos(start, start + bare.len()))
    }

    fn blocks(
        &mut self,
        file: Option<&String>,
        node: Pos,
        (own, is_definition): (&OwnSource, bool),
        view: SourceView<'_>,
    ) -> &WrittenBlocks {
        let id = (file.cloned(), (node.start(), node.end()), own.clone());
        let blocks = self.nodes.entry(id);
        blocks.or_insert_with(|| WrittenBlocks::read(view, node, own, is_definition))
    }
}

/// The key parts in the attribute blocks of a node, with offsets into the source.
struct WrittenBlocks {
    keys: Vec<WrittenKey>,
    /// The key parts of [`hidden_blocks`], read once a key is not in `keys`.
    hidden: OnceCell<Vec<KeyPart>>,
    /// Where each key gets its value, by its name in lowercase.
    values: OnceCell<HashMap<String, Range<usize>>>,
}

struct WrittenKey {
    part: KeyPart,
    place: Place,
}

/// Where an attribute block stands in its node. A later variant wins over an earlier one.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    Elsewhere,
    /// The first line behind the attribute lines, which holds the opener of a block.
    FirstLine,
    /// The end of the node, glued behind an inline node.
    End,
    /// The attribute lines above a block.
    Lead,
    /// Behind the destination or title of a link definition.
    Tail,
}

/// An attribute block and its key parts.
struct Block {
    span: Range<usize>,
    keys: Vec<KeyPart>,
}

impl WrittenBlocks {
    fn read(view: SourceView<'_>, node: Pos, own: &OwnSource, is_definition: bool) -> Self {
        let start = view.decoded_offset(node.start());
        let end = view.decoded_offset(node.end());
        let text = view.text().get(..end).unwrap_or_default();
        let blocks = attribute_blocks(text, own, view);
        Self {
            keys: if is_definition {
                Self::of_definition(text, start, blocks)
            } else {
                Self::placed(text, start, blocks, own.literal)
            },
            hidden: OnceCell::new(),
            values: OnceCell::new(),
        }
    }

    /// The keys of `blocks` in the link definition that is `text` from `start` on. A block can also be a part of its
    /// label, destination or title (C2-B-083).
    fn of_definition(text: &str, start: usize, blocks: Vec<Block>) -> Vec<WrittenKey> {
        // Only attribute and comment lines stand above the line with the label, and only a title or a block below it.
        let (mut line, mut at) = (start, start);
        let mut comments = Vec::new();
        for part in text.get(start..).unwrap_or_default().split_inclusive('\n') {
            let end = at + part.len();
            match part.trim_start() {
                label if label.starts_with('[') => line = at,
                comment if comment.starts_with("%%") => comments.push(at..end),
                _ => {}
            }
            at = end;
        }
        let in_comment = |at: usize| {
            let next = comments.partition_point(|comment| comment.end <= at);
            comments.get(next).is_some_and(|comment| comment.contains(&at))
        };
        let is_tail = |span: &Range<usize>| {
            let before = text.get(line..span.start).unwrap_or_default();
            let head = before.trim();
            is_blank(text, span.end..text.len())
                && before.ends_with([' ', '\t', '\n'])
                && (head.contains('\n') || before.ends_with('\n') || link_def(head).is_some())
        };
        let placed = blocks.into_iter().flat_map(|block| {
            let place = if in_comment(block.span.start) {
                Place::Elsewhere
            } else if block.span.start < line {
                Place::Lead
            } else if is_tail(&block.span) {
                Place::Tail
            } else {
                Place::Elsewhere
            };
            let keys = block.keys.into_iter();
            keys.map(move |part| WrittenKey { part, place })
        });
        placed.collect()
    }

    /// The keys of `blocks` in the node that is `text` from `start` on.
    fn placed(text: &str, start: usize, blocks: Vec<Block>, literal: bool) -> Vec<WrittenKey> {
        let mut lead = start;
        for block in &blocks {
            if !is_blank(text, lead..block.span.start) {
                break;
            }
            lead = block.span.end;
        }
        let first_line = first_line_end(text, lead);
        let mut tail = text.len();
        for block in blocks.iter().rev().filter(|_| !literal) {
            if block.span.end != tail {
                break;
            }
            tail = block.span.start;
        }
        let place = |open: usize| {
            if open < lead {
                Place::Lead
            } else if open >= tail {
                Place::End
            } else if open < first_line {
                Place::FirstLine
            } else {
                Place::Elsewhere
            }
        };
        blocks
            .into_iter()
            .flat_map(|block| {
                let place = place(block.span.start);
                block
                    .keys
                    .into_iter()
                    .map(move |part| WrittenKey { part, place })
            })
            .collect()
    }

    /// The attribute that gives `key` its value in a link definition.
    fn last(&self, key: &str) -> Option<Range<usize>> {
        let values = self.values.get_or_init(|| {
            let mut best: HashMap<String, &WrittenKey> = HashMap::new();
            for written in &self.keys {
                let known = best.entry(written.part.key.to_ascii_lowercase()).or_insert(written);
                if written.place >= known.place {
                    *known = written;
                }
            }
            let ranges = best.into_iter();
            ranges.map(|(key, written)| (key, written.part.at.clone())).collect()
        });
        values.get(&key.to_ascii_lowercase()).cloned()
    }

    /// The last of the best places, since a later value of a key wins (C2-A-035).
    fn find(&self, view: SourceView<'_>, node: Pos, loss: &CarrierLoss) -> Option<Range<usize>> {
        let is_lost =
            |part: &KeyPart| part.value == loss.value && part.key.eq_ignore_ascii_case(&loss.key);
        let found = self
            .keys
            .iter()
            .filter(|written| is_lost(&written.part))
            .max_by_key(|written| written.place)
            .map(|written| &written.part);
        let hidden = || {
            let parts = self.hidden.get_or_init(|| {
                let text = view.text().get(..view.decoded_offset(node.end()));
                let blocks = hidden_blocks(text.unwrap_or_default(), &loss.own, view);
                blocks.into_iter().flat_map(|block| block.keys).collect()
            });
            parts.iter().rfind(|part| is_lost(part))
        };
        Some(found.or_else(hidden)?.at.clone())
    }
}

/// How many braces at the end of a node [`hidden_blocks`] tries, which keeps it linear.
const HIDDEN_OPENERS: usize = 32;

/// The blocks that the scan of [`attribute_blocks`] can miss: the first one of a cell, which starts with alignment
/// marks (C2-B-182), and the ones at the end, where a brace in a destination reads on into them.
fn hidden_blocks(text: &str, own: &OwnSource, view: SourceView<'_>) -> Vec<Block> {
    if own.literal {
        return Vec::new();
    }
    let gap = |gap: Option<&(u32, u32)>| {
        let &(start, end) = gap?;
        let start = view.decoded_offset(start as usize);
        Some((start, text.get(start..view.decoded_offset(end as usize))?))
    };
    let first = gap(own.gaps.first()).and_then(|(start, gap)| {
        let open = start + gap.find('{')?;
        let (keys, close) =
            key_parts_from(text, open + 1 + cell_marks(text.as_bytes(), open));
        let span = open..close?;
        Some(Block { span, keys })
    });
    let mut blocks = Vec::from_iter(first);
    if let Some((start, gap)) = gap(own.gaps.last()) {
        let mut starts = vec![text.len()];
        let opens = gap.rmatch_indices('{').take(HIDDEN_OPENERS);
        let glued = opens.filter_map(|(at, _)| {
            let open = start + at;
            let (keys, close) = key_parts_from(text, open + 1);
            let span = open..close.filter(|close| starts.contains(close))?;
            starts.push(open);
            Some(Block { span, keys })
        });
        let mut glued: Vec<_> = glued.collect();
        glued.reverse();
        blocks.append(&mut glued);
    }
    blocks
}

/// The attribute blocks that open in the source of the node itself.
fn attribute_blocks(text: &str, own: &OwnSource, view: SourceView<'_>) -> Vec<Block> {
    let mut memo = BlockMemo::default();
    let mut blocks = Vec::new();
    let gaps = own.gaps.iter();
    let gaps = gaps.map(|gap| view.decoded_offset(gap.0 as usize)..view.decoded_offset(gap.1 as usize));
    let mut from = 0;
    // The end of the attribute lines, and of the opener below them once a brace stands behind more than blanks.
    let mut lead = own.gaps.first().map_or(0, |gap| view.decoded_offset(gap.0 as usize));
    let mut opener_end = None;
    for gap in gaps {
        from = from.max(gap.start);
        while let Some(open) = text
            .get(from..gap.end)
            .and_then(|gap| gap.find('{'))
            .map(|at| from + at)
        {
            if own.literal && opener_end.is_none() && !is_blank(text, lead..open) {
                opener_end = Some(first_line_end(text, lead));
            }
            if opener_end.is_some_and(|end| open >= end) {
                return blocks;
            }
            let Some((_, close)) = memo.parse(text, open) else {
                from = open + 1;
                continue;
            };
            blocks.push(Block {
                span: open..close,
                keys: key_parts(text, open),
            });
            if opener_end.is_none() {
                lead = close;
            }
            from = close;
        }
    }
    blocks
}

/// Whether `range` of `text` holds only blanks, line ends and quote marks.
fn is_blank(text: &str, range: Range<usize>) -> bool {
    text.get(range).is_some_and(|text| {
        text.bytes()
            .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n' | b'>'))
    })
}

/// The end of the first line of `text` behind `from` that holds more than quote marks.
fn first_line_end(text: &str, from: usize) -> usize {
    let rest = text.get(from..).unwrap_or_default();
    let filled = rest
        .find(|c| !matches!(c, ' ' | '\t' | '\r' | '\n' | '>'))
        .unwrap_or(rest.len());
    let line = rest.get(filled..).unwrap_or_default();
    line.find('\n').map_or(text.len(), |at| from + filled + at)
}
