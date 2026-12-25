//! C2-W-117: compares blocks that the source loses as nodes with what the parse gives for them, so that the texts in and
//! behind them are still compared.

use super::super::inline::is_blank_content;
use super::super::node::{children, id};
use super::super::read_form::{ReadBlock, form};
use super::super::state::Writer;
use super::compare::{compare_block, compare_leaf_content, missing_block};
use super::unheld::disappears_at_lf;
use super::{Check, escape_line_start};
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::view::{Arr, V};
use crate::write::node::kind;

/// Compares `es` with the parse `as_` by what the parse meets for each of them. False where `es` reads back in its own
/// blocks.
pub(super) fn compare<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: Arr<'t>,
    as_: Arr<'_>,
) -> bool {
    if w.sp.lost.is_empty() {
        return false;
    }
    let mut blocks = Vec::new();
    let mut stand_ins = AddrSet::default();
    let mut differs = false;
    for e in es {
        if is_left_out(w, e) {
            differs = true;
            continue;
        }
        if kind(e) == NodeKind::DefinitionList {
            let read = form(w, e);
            if let Some(read_blocks) = &read.blocks {
                differs = true;
                blocks.extend(read_blocks.iter().cloned());
                stand_ins.extend(&read.stand_ins);
                continue;
            }
        }
        blocks.push(ReadBlock::Whole(e));
    }
    if !differs {
        return false;
    }
    let losses = c.losses.len();
    compare_read(w, c, &blocks, as_);
    drop_stand_ins(c, &stand_ins, losses);
    true
}

/// Whether the writer left `node` out: a paragraph without children, or a heading or term whose marker alone is text.
fn is_left_out(w: &Writer<'_>, node: V<'_>) -> bool {
    let is_blank = match kind(node) {
        NodeKind::Heading | NodeKind::DefinitionTerm => is_blank_content(children(node)),
        NodeKind::Paragraph => children(node).is_empty(),
        _ => false,
    };
    is_blank && w.is_lost(node)
}

fn compare_read<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, blocks: &[ReadBlock<'t>], as_: Arr<'_>) {
    let mut read = as_.iter();
    let mut skipped = 0;
    for block in blocks {
        if let ReadBlock::Whole(e) = block
            && blocks.len() > as_.len() + skipped
            && disappears_at_lf(*e)
        {
            missing_block(w, c, *e);
            skipped += 1;
            continue;
        }
        let Some(a) = read.next() else { break };
        let is_aligned = match block {
            ReadBlock::Whole(e) => compare_block(w, c, *e, a),
            ReadBlock::Leaf(owner, nodes) => {
                let is_leaf = matches!(kind(a), NodeKind::Paragraph | NodeKind::DefinitionTerm);
                if is_leaf {
                    compare_leaf_content(w, c, *owner, (nodes, Some(nodes)), a);
                } else {
                    escape_line_start(w, c, nodes, 0, *owner);
                }
                is_leaf
            }
            ReadBlock::Container(node, inner) => {
                let is_same = kind(a) == kind(*node);
                if is_same {
                    let body = c.body.inside(kind(a));
                    let outer = std::mem::replace(&mut c.body, body);
                    compare_read(w, c, inner, children(a));
                    c.body = outer;
                }
                is_same
            }
            ReadBlock::List(entries) => {
                let is_same = kind(a) == NodeKind::DefinitionList;
                if is_same {
                    compare_read(w, c, entries, children(a));
                }
                is_same
            }
        };
        if !is_aligned {
            c.misaligned = true;
            return;
        }
    }
    c.misaligned |= blocks.len() != as_.len() + skipped;
}

/// Takes back what the comparison asked of the nodes that stand for a marker, which is lost already.
fn drop_stand_ins(c: &mut Check<'_>, stand_ins: &AddrSet<usize>, losses: usize) {
    if stand_ins.is_empty() {
        return;
    }
    let kept = c.losses.split_off(losses.min(c.losses.len()));
    let own = |node: V<'_>| !stand_ins.contains(&id(node));
    c.losses
        .extend(kept.into_iter().filter(|(node, _)| own(*node)));
    c.take_escapes_if(|node, _| !own(node));
    c.forms.retain(|node| own(*node));
    c.trials.retain(|(node, _)| own(*node));
    c.constructs.retain(|(node, _)| own(*node));
}
