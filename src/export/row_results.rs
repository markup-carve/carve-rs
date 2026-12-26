//! The rows of a claimed list table, which the Markdown export writes. Resolution reads the fallback, so the caption
//! numbers, the heading ids and the references of the rows take their results from there.

use super::note_labels::written;
use crate::ast::{BlockExtension, Node};
use crate::hash::AddrMap;
use crate::resolve::view::slot;
use crate::resolve::walk::visit_mut;
use std::collections::BTreeMap;

/// Gives each caption number, heading and reference in the rows of `x` the result of its twin in the fallback.
pub(super) fn fill(x: &mut BlockExtension<'_>) {
    let mut results = AddrMap::default();
    // The kinds pair up apart, so a claim that changes the references of a row leaves the others alone.
    let mut paired = [false; 3];
    // The fallback can hold an include of the rows unexpanded; what stands outside it pairs up all the same.
    for includes in [true, false] {
        let rows = resolved(slot(x, "rows"), true, includes);
        if rows.iter().all(Vec::is_empty) {
            break;
        }
        let twins = resolved(&*x.fallback, false, includes);
        for ((paired, rows), twins) in paired.iter_mut().zip(rows).zip(twins) {
            if !*paired && is_pair(&rows, &twins) {
                *paired = true;
                let found = rows
                    .iter()
                    .zip(twins)
                    .map(|((at, _), (_, twin))| (*at, twin));
                results.extend(found);
            } else if !*paired && includes {
                results.extend(by_key(&rows, &twins));
            }
        }
        if paired == [true; 3] {
            break;
        }
    }
    if results.is_empty() {
        return;
    }
    for slot in x.slots.as_deref_mut().unwrap_or_default() {
        visit_mut(slot.nodes, true, |node| {
            if let Some(result) = results.get(&node.payload_addr()) {
                result.set(node);
            }
            true
        });
    }
}

type Results<'a> = Vec<(usize, Resolved<'a>)>;

fn is_pair(rows: &Results<'_>, twins: &Results<'_>) -> bool {
    rows.len() == twins.len() && rows.iter().zip(twins).all(|((_, a), (_, b))| a.is_twin(b))
}

/// The results of `rows` whose key has one target in the fallback, within one file. A claim inside a row can leave a
/// reference out there.
fn by_key<'a>(rows: &Results<'a>, twins: &Results<'a>) -> Results<'a> {
    let mut targets = BTreeMap::new();
    for (_, twin) in twins {
        if let Resolved::Reference {
            kind, file, key, ..
        } = twin
        {
            let target = targets.entry((*kind, *file, *key)).or_insert(Some(*twin));
            *target = target.filter(|known| known == twin);
        }
    }
    let find = |(at, row): &(usize, Resolved<'a>)| {
        let Resolved::Reference {
            kind, file, key, ..
        } = row
        else {
            return None;
        };
        let of = |kind| targets.get(&(kind, *file, *key)).copied();
        // A link and an image read the same definition, but only a link can name a heading instead.
        let twin = of(*kind).or_else(|| match kind {
            Kind::Link => of(Kind::Image),
            Kind::Image => of(Kind::Link).filter(|twin| !twin.is_some_and(|twin| twin.is_local())),
            Kind::Xref => None,
        });
        Some((*at, twin??))
    };
    rows.iter().filter_map(find).collect()
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Link,
    Image,
    Xref,
}

/// What resolution finds for a node.
#[derive(Clone, Copy, PartialEq)]
enum Resolved<'a> {
    Number(Option<i64>),
    Heading(Option<&'a str>),
    Reference {
        kind: Kind,
        /// The included file that holds the reference.
        file: Option<&'a str>,
        key: &'a str,
        target: Option<&'a str>,
        title: Option<&'a str>,
    },
}

impl<'a> Resolved<'a> {
    fn of(node: &Node<'a>, file: Option<&'a str>) -> Option<Self> {
        let (kind, key, target, title) = match node {
            Node::CaptionNumber(x) => return Some(Self::Number(x.n)),
            Node::Heading(x) => return Some(Self::Heading(x.generated_id)),
            Node::Link(x) => (Kind::Link, x.key?, x.href, x.tooltip),
            Node::Image(x) => (Kind::Image, x.key?, x.src, x.tooltip),
            Node::Xref(x) => (Kind::Xref, x.key, x.href, None),
            _ => return None,
        };
        Some(Self::Reference {
            kind,
            file,
            key,
            target,
            title,
        })
    }

    fn is_twin(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Number(_), Self::Number(_)) | (Self::Heading(_), Self::Heading(_)) => true,
            (
                Self::Reference {
                    kind, file, key, ..
                },
                Self::Reference {
                    kind: other_kind,
                    file: other_file,
                    key: other_key,
                    ..
                },
            ) => (kind, file, key) == (other_kind, other_file, other_key),
            _ => false,
        }
    }

    fn is_local(&self) -> bool {
        matches!(self, Self::Reference { target: Some(target), .. } if target.starts_with('#'))
    }

    fn set(&self, node: &mut Node<'a>) {
        match (node, self) {
            (Node::CaptionNumber(x), Self::Number(n)) => x.n = n.or(x.n),
            (Node::Heading(x), Self::Heading(id)) => x.generated_id = id.or(x.generated_id),
            (Node::Link(x), Self::Reference { target, title, .. }) if target.is_some() => {
                (x.href, x.tooltip) = (*target, *title);
            }
            (Node::Image(x), Self::Reference { target, title, .. }) if target.is_some() => {
                (x.src, x.tooltip) = (*target, *title);
            }
            (Node::Xref(x), Self::Reference { target, .. }) => x.href = target.or(x.href),
            _ => {}
        }
    }
}

/// The nodes below `nodes` that resolution gives a result, by address and in source order, in the rows of the list
/// tables or in their fallback: the caption numbers, the headings, then the references.
fn resolved<'a>(nodes: &[Node<'a>], rows: bool, includes: bool) -> [Results<'a>; 3] {
    let [mut numbers, mut headings, mut references] = [Vec::new(), Vec::new(), Vec::new()];
    let mut pending: Vec<_> = nodes.iter().rev().map(|node| (node, None)).collect();
    while let Some((node, file)) = pending.pop() {
        let file = match node {
            Node::Include(_) if !includes => continue,
            Node::Include(x) => x.file,
            _ => file,
        };
        if let Some(result) = Resolved::of(node, file) {
            let out = match result {
                Resolved::Number(_) => &mut numbers,
                Resolved::Heading(_) => &mut headings,
                Resolved::Reference { .. } => &mut references,
            };
            out.push((node.payload_addr(), result));
        }
        let lists = written(node, rows);
        let below = lists.into_iter().flatten().rev();
        pending.extend(below.map(|node| (node, file)));
    }
    [numbers, headings, references]
}
