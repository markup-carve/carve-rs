//! Pairs each node of the flattened copy with the node of the supplied tree it stands for.

use super::super::node::{N, children};
use super::cell_marks::{ruby_pairs, slot};
use super::{Origin, Out, Slot, is_table_cell};
use std::collections::VecDeque;

impl<'t> Slot<'t> {
    /// [`Flat::each_origin`] below the copy of the slot; nodes that stand as they are go to `pending`.
    pub(super) fn each_origin(
        &self,
        copy: N<'t>,
        f: &mut dyn FnMut(N<'t>, Origin<'t>),
        pending: &mut Vec<(N<'t>, N<'t>)>,
    ) {
        let Some(paragraph) = children(copy).first() else {
            return;
        };
        // The paragraph of a caption stands for its first block.
        let node = if is_table_cell(self.node) && !self.split {
            Some(self.node)
        } else {
            children(self.node).first()
        };
        let same = self.split;
        f(paragraph, Origin::of(node, same));
        // Breadth first, so the parts of one mark come in document order.
        let mut lists = VecDeque::from([(children(paragraph), &self.content)]);
        while let Some((copies, content)) = lists.pop_front() {
            for (copy, out) in copies.iter().zip(content) {
                let node = match out {
                    Out::Kept(node) => {
                        pending.push((copy, *node));
                        continue;
                    }
                    Out::Parent(node, inner)
                    | Out::Part {
                        node,
                        content: inner,
                        ..
                    } => {
                        lists.push_back((children(copy), inner));
                        // The fallback of an extension stands as it is.
                        let fallback = slot(copy, "fallback").iter();
                        pending.extend(fallback.zip(slot(*node, "fallback")));
                        Some(*node)
                    }
                    Out::Ruby(node, bases) => {
                        let pairs = ruby_pairs(copy).iter().zip(ruby_pairs(*node));
                        for ((copy, pair), base) in pairs.zip(bases) {
                            let Some(base) = base else {
                                pending.push((copy, pair));
                                continue;
                            };
                            f(copy, Origin::of(Some(pair), false));
                            lists.push_back((slot(copy, "base"), base));
                            pending.extend(
                                slot(copy, "annotation")
                                    .iter()
                                    .zip(slot(pair, "annotation")),
                            );
                        }
                        Some(*node)
                    }
                    Out::Raw(node) => Some(*node),
                    Out::Text(_) | Out::Break => None,
                };
                let origin = Origin::of(node, false);
                let part = matches!(out, Out::Part { .. });
                f(copy, Origin { part, ..origin });
            }
        }
    }
}
