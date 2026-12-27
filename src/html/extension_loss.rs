//! The losses of extension nodes and their place in the record (C2-A-173, C2-H-205).

use super::destination::DestinationField;
use super::{Node, Renderer, TreeParts};
use crate::api::extension::CoreReport;
use crate::ast::Pos;
use crate::hash::AddrMap;
use crate::resolve::order::{Note, addr, all_slots};

pub(crate) const FALLBACK: &str = "extension-fallback-rendered";
pub(crate) const FAILED: &str = "extension-renderer-failed";

/// An extension node written through its fallback, for want of a renderer or because it failed.
pub(crate) struct ExtensionLoss {
    pub site: usize,
    pub name: String,
    pub pos: Option<Pos>,
    pub file: Option<String>,
    /// Why a renderer kept the core output, in place of the message of the table.
    pub reason: Option<String>,
}

impl ExtensionLoss {
    pub(crate) fn is(code: &str) -> bool {
        matches!(code, FALLBACK | FAILED)
    }

    /// The message of a kept core output or a failed renderer (C2-X-050), which the message table leaves to the engine.
    pub(crate) fn message(&self, code: &str) -> Option<String> {
        self.reason.clone().or_else(|| {
            (code == FAILED).then(|| {
                format!(
                    "The renderer of the extension \"{}\" failed; its fallback was written unresolved",
                    self.name
                )
            })
        })
    }
}

impl<'a> Renderer<'_, 'a> {
    pub(super) fn extension_loss(&mut self, code: &'static str, n: &Node<'a>) {
        self.extension_loss_at(code, n, n, None);
    }

    /// A renderer of `n` chose the core output of its node.
    pub(super) fn core_output_loss(&mut self, n: &Node<'a>, report: &CoreReport) {
        self.extension_loss_at(FALLBACK, n, report.node(n), Some(report.message.clone()));
    }

    fn extension_loss_at(&mut self, code: &'static str, n: &Node<'a>, at: &Node<'a>, reason: Option<String>) {
        let name = match n {
            Node::BlockExtension(ext) => ext.name,
            Node::InlineExtension(ext) => ext.name,
            _ => return,
        };
        self.losses.push(code);
        self.extension_losses.push(ExtensionLoss {
            site: addr(at),
            name: name.to_string(),
            pos: at.pos().copied(),
            file: self.file_of(at.pos()),
            reason,
        });
    }
}

/// One loss, with its index among the records of its kind.
#[derive(Clone, Copy)]
enum Record {
    Extension(usize),
    Carrier(usize),
    Destination(usize),
    Other,
}

/// C2-H-205: the attribute walk runs before the first block, so its losses move behind the
/// extension nodes the render reached no later than their node.
pub(super) fn attributes_behind_extensions<'a>(
    parts: &mut TreeParts,
    nodes: &[Node<'a>],
    notes: &[Note<'_, 'a>],
    placing: Option<usize>,
) {
    let records = records(parts);
    let holds = |site: fn(&TreeParts, Record) -> Option<usize>| records.iter().any(|record| site(parts, *record).is_some());
    if !holds(extension_site) || !holds(attribute_site) {
        return;
    }
    let order = tree_order(parts, &written(nodes, notes, placing));
    let reached = reached_extensions(parts, &records, &order);
    let mut moved: Vec<(usize, bool, usize)> = records
        .iter()
        .enumerate()
        .map(|(at, record)| {
            let last = attribute_site(parts, *record)
                .and_then(|site| order.get(&site))
                .and_then(|rank| last_reached(&reached, *rank))
                .filter(|last| *last > at);
            (last.unwrap_or(at), last.is_some(), at)
        })
        .collect();
    if moved.iter().any(|(_, behind, _)| *behind) {
        moved.sort_unstable();
        let from: Vec<usize> = moved.into_iter().map(|(_, _, at)| at).collect();
        permute(parts, &records, &from);
    }
}

fn records(parts: &TreeParts) -> Vec<Record> {
    let (mut extensions, mut carriers, mut destinations) = (0.., 0.., 0..);
    parts
        .losses
        .iter()
        .map(|code| match *code {
            "carrier-attribute-dropped" => carriers.next().map(Record::Carrier),
            "destination-denied" => destinations.next().map(Record::Destination),
            code if ExtensionLoss::is(code) => extensions.next().map(Record::Extension),
            _ => None,
        })
        .map(|record| record.unwrap_or(Record::Other))
        .collect()
}

/// The node of a loss that the attribute walk reported.
fn attribute_site(parts: &TreeParts, record: Record) -> Option<usize> {
    match record {
        Record::Carrier(at) => parts.carriers.get(at)?.site,
        Record::Destination(at) => match parts.destinations.get(at)?.site {
            Some((site, DestinationField::Attribute(_))) => Some(site),
            _ => None,
        },
        Record::Extension(_) | Record::Other => None,
    }
}

/// The extension node of a loss that its fallback or the output of its renderer reported.
fn extension_site(parts: &TreeParts, record: Record) -> Option<usize> {
    match record {
        Record::Extension(at) => Some(parts.extensions.get(at)?.site),
        Record::Destination(at) => match parts.destinations.get(at)?.site {
            Some((site, DestinationField::Output)) => Some(site),
            _ => None,
        },
        Record::Carrier(_) | Record::Other => None,
    }
}

/// The blocks in the order the render writes them: the notes at their directive or at the end.
fn written<'r, 'a>(nodes: &'r [Node<'a>], notes: &[Note<'r, 'a>], placing: Option<usize>) -> Vec<&'r Node<'a>> {
    let at = nodes.iter().position(|node| Some(addr(node)) == placing);
    let (before, after) = nodes.split_at(at.map_or(nodes.len(), |at| at + 1));
    let blocks = |nodes: &'r [Node<'a>]| nodes.iter().filter(|node| !matches!(node, Node::Footnote(_)));
    blocks(before)
        .chain(notes.iter().map(|note| note.node))
        .chain(blocks(after))
        .collect()
}

/// The rank of each node a loss names. A note below another node is written with the notes.
fn tree_order(parts: &TreeParts, roots: &[&Node<'_>]) -> AddrMap<usize, usize> {
    let mut order: AddrMap<usize, usize> = parts
        .extensions
        .iter()
        .map(|loss| loss.site)
        .chain(parts.carriers.iter().filter_map(|loss| loss.site))
        .chain(parts.destinations.iter().filter_map(|loss| Some(loss.site.as_ref()?.0)))
        .map(|site| (site, usize::MAX))
        .collect();
    let mut rank = 0;
    let mut pending = Vec::new();
    for root in roots {
        pending.push(*root);
        while let Some(node) = pending.pop() {
            if matches!(node, Node::Footnote(_) | Node::InlineFootnote(_)) && !std::ptr::eq(node, *root) {
                continue;
            }
            if let Some(slot) = order.get_mut(&addr(node)) {
                *slot = rank;
                rank += 1;
            }
            let start = pending.len();
            pending.extend(all_slots(node));
            if let Some(below) = pending.get_mut(start..) {
                below.reverse();
            }
        }
    }
    order.retain(|_, rank| *rank != usize::MAX);
    order
}

/// The ranks of the extension losses in tree order, each with the last loss at or before that rank.
fn reached_extensions(parts: &TreeParts, records: &[Record], order: &AddrMap<usize, usize>) -> Vec<(usize, usize)> {
    let mut reached: Vec<(usize, usize)> = records
        .iter()
        .enumerate()
        .filter_map(|(at, record)| Some((*order.get(&extension_site(parts, *record)?)?, at)))
        .collect();
    reached.sort_unstable();
    let mut last = 0;
    for (_, at) in &mut reached {
        last = last.max(*at);
        *at = last;
    }
    reached
}

fn last_reached(reached: &[(usize, usize)], rank: usize) -> Option<usize> {
    let end = reached.partition_point(|(at, _)| *at <= rank);
    reached.get(end.checked_sub(1)?).map(|(_, last)| *last)
}

/// Puts the loss at `from[i]` at `i`, and its record with it.
fn permute(parts: &mut TreeParts, records: &[Record], from: &[usize]) {
    let codes = std::mem::take(&mut parts.losses);
    let mut carriers: Vec<_> = parts.carriers.drain(..).map(Some).collect();
    let mut destinations: Vec<_> = parts.destinations.drain(..).map(Some).collect();
    let mut to = vec![0; from.len()];
    for (new, old) in from.iter().enumerate() {
        if let Some(slot) = to.get_mut(*old) {
            *slot = new;
        }
        parts.losses.extend(codes.get(*old).copied());
        match records.get(*old) {
            Some(Record::Carrier(at)) => parts.carriers.extend(carriers.get_mut(*at).and_then(Option::take)),
            Some(Record::Destination(at)) => {
                parts.destinations.extend(destinations.get_mut(*at).and_then(Option::take));
            }
            // The extension losses keep their order among themselves.
            _ => {}
        }
    }
    for (at, _) in &mut parts.spellings {
        *at = to.get(*at).copied().unwrap_or(*at);
    }
}
