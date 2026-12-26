//! C2-W-112: the first node of an adjacent code run carries the joined value.

use super::code_value::join_blank_lines;
use super::inline::{holds_nothing, joins_next_code};
use super::node::{for_each_slot, has, id, text, ty};
use super::state::{Loss, Writer};
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::view::V;
use crate::write::node::kind;

/// A joined code run reads back with its first node carrying all values. The
/// later nodes lose their boundary; the carrier itself does not lose its kind.
pub(super) fn suppress_carrier_losses(w: &mut Writer<'_>, root: V<'_>) {
    if !w.sp.losses.iter().any(|loss| {
        loss.code == "structure-unspellable"
            && loss.message == "Carve source cannot spell a code node here"
    }) {
        return;
    }
    let mut carriers = AddrSet::default();
    let (mut attrs_lost, mut values_lost) = lost_fields(w);
    let mut pending = vec![(root, false)];
    while let Some((parent, above)) = pending.pop() {
        let in_line = above || kind(parent) == NodeKind::Line;
        for_each_slot(parent, false, &mut |slot, _, _| {
            // A pair that is left out stands between no two spans.
            let nodes: Vec<_> = slot.iter().filter(|node| !holds_nothing(*node)).collect();
            report_empty_value_losses(w, &nodes, &mut attrs_lost, &mut values_lost);
            for (at, pair) in nodes.windows(2).enumerate() {
                let [first, _] = pair else { continue };
                if carrier_survives(w, &nodes, at, in_line) {
                    carriers.insert(id(*first));
                }
            }
            pending.extend(nodes.into_iter().map(|node| (node, in_line)));
        });
    }
    if !carriers.is_empty() {
        w.sp.losses.retain(|loss| {
            loss.code != "structure-unspellable"
                || !loss.node.is_some_and(|node| carriers.contains(&node))
        });
        for carrier in carriers {
            w.sp.lost.remove_place(carrier, None);
        }
    }
    drop_values_of_lost_nodes(w, &values_lost);
}

/// C2-W-117: the loss of a code span covers that of its value.
fn drop_values_of_lost_nodes(w: &mut Writer<'_>, values_lost: &AddrSet<usize>) {
    let covered: AddrSet<usize> = (values_lost.iter().copied())
        .filter(|node| w.sp.lost.contains_place(*node, None))
        .collect();
    w.sp.losses.retain(|loss| {
        loss.step.as_deref() != Some("/value")
            || !loss.node.is_some_and(|node| covered.contains(&node))
    });
}

/// The nodes whose attributes and whose value are reported as lost.
fn lost_fields(w: &Writer<'_>) -> (AddrSet<usize>, AddrSet<usize>) {
    let mut attrs_lost = AddrSet::default();
    let mut values_lost = AddrSet::default();
    for loss in &w.sp.losses {
        if loss.code == "field-unspellable"
            && let Some(node) = loss.node
        {
            match loss.step.as_deref() {
                Some("/attrs") => {
                    attrs_lost.insert(node);
                }
                Some("/value") => {
                    values_lost.insert(node);
                }
                _ => {}
            }
        }
    }
    (attrs_lost, values_lost)
}

fn report_empty_value_losses(
    w: &mut Writer<'_>,
    nodes: &[V<'_>],
    attrs_lost: &mut AddrSet<usize>,
    values_lost: &mut AddrSet<usize>,
) {
    for pair in nodes.windows(2) {
        let [first, second] = pair else { continue };
        if kind(*first) != NodeKind::Code
            || kind(*second) != NodeKind::Code
            || !text(*first).is_empty()
            || !has(*first, "attrs")
        {
            continue;
        }
        if attrs_lost.contains(&id(*first)) && !values_lost.contains(&id(*first)) {
            w.sp.losses.push(Loss {
                code: "field-unspellable",
                message: format!(
                    "Carve source cannot spell field value of a {} node here",
                    ty(*first)
                ),
                node: Some(id(*first)),
                step: Some("/value".into()),
                at: None,
                holds_fallback: false,
            });
            values_lost.insert(id(*first));
        }
        // The following attribute suffix belongs to the later code node.
        // Even when it has the same spelling, it cannot preserve the first
        // node's attributes after that node's empty value absorbs its suffix.
        if has(*second, "attrs")
            && values_lost.contains(&id(*first))
            && !attrs_lost.contains(&id(*first))
        {
            w.sp.losses.push(Loss {
                code: "field-unspellable",
                message: format!(
                    "Carve source cannot spell field attrs of a {} node here",
                    ty(*first)
                ),
                node: Some(id(*first)),
                step: Some("/attrs".into()),
                at: None,
                holds_fallback: false,
            });
            attrs_lost.insert(id(*first));
        }
    }
}

/// Whether the run that starts at `at` reads back as one span. `in_line` tells of a line block, where a line feed ends it.
fn carrier_survives(w: &Writer<'_>, nodes: &[V<'_>], at: usize, in_line: bool) -> bool {
    if (at > 0 && joins_next_code(nodes, at - 1))
        || !joins_next_code(nodes, at)
        || !(nodes.get(at + 1)).is_some_and(|second| w.sp.lost.contains(id(*second)))
    {
        return false;
    }
    let run = nodes.get(at..).unwrap_or_default();
    let count = run.iter().take_while(|n| kind(**n) == NodeKind::Code);
    let (run, behind) = run.split_at(count.count());
    // The run of a raw inline behind the spans closes no span of theirs, and all of them are raw.
    if behind
        .first()
        .is_some_and(|n| kind(*n) == NodeKind::RawInline)
    {
        return false;
    }
    let joined: String = run.iter().map(|node| text(*node)).collect();
    let written = join_blank_lines(&joined);
    let is_cut = has_blank_line(&written) || in_line && written.contains('\n');
    !written.is_empty() && !is_cut
}

fn has_blank_line(value: &str) -> bool {
    value
        .split_terminator('\n')
        .skip(1)
        .any(|line| line.trim_matches([' ', '\t', '\r']).is_empty())
}
