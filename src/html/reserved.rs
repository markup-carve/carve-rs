//! Reserved attributes and denied destinations (C2-H-116), reported where the render writes the
//! attributes of a node (C2-H-205).
use super::attrs::Filter;
use super::ext_output::{Hooked, Taken};
use super::inline::{KeyOrigin, Merged};
use super::{
    CarrierLoss, DestinationLoss, DestinationOrigin, Node, OwnSource, Renderer, attrs, destination,
    url,
};
use crate::ast::preorder::{Lists, View, reverse_from};
use crate::ast::{Pos, Table, owned};
use crate::hash::{AddrMap, AddrSet};
use crate::resolve::files::LinkDefinition;
use crate::resolve::order::{addr, all_slots};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

/// Whether a `roundtrip` render reserves `key`, in any letter case.
pub(crate) fn reserved(key: &str) -> bool {
    attrs::RESERVED
        .iter()
        .any(|name| name.eq_ignore_ascii_case(key))
}

/// Visits `n` and what it holds, each with its number, until `visit` gives false. A copy of `n` has the same numbers.
fn numbered<'n, N: Lists>(n: &'n N, mut visit: impl FnMut(usize, &'n N) -> bool) {
    let mut pending = vec![std::slice::from_ref(n)];
    let mut number = 0;
    while let Some(nodes) = pending.pop() {
        let Some((node, rest)) = nodes.split_first() else {
            continue;
        };
        if !visit(number, node) {
            return;
        }
        number += 1;
        pending.push(rest);
        let start = pending.len();
        let mut named = false;
        node.lists(View::All, &mut |slot, list| {
            named |= slot;
            pending.push(list);
        });
        // A renderer reads the slots of an extension node, not the same nodes in its fallback, the second list.
        if let Some(behind_children) = pending.get_mut(start + 1..).filter(|_| named) {
            behind_children.rotate_left(1);
        }
        reverse_from(&mut pending, start);
    }
}

/// The number in `n` of each node of `wanted`, by address.
pub(super) fn numbers_of<N: Lists>(n: &N, wanted: &AddrSet<usize>) -> AddrMap<usize, usize> {
    let mut numbers = AddrMap::default();
    if !wanted.is_empty() {
        numbered(n, |number, node| {
            let at = std::ptr::from_ref(node).addr();
            if wanted.contains(&at) {
                numbers.insert(at, number);
            }
            numbers.len() < wanted.len()
        });
    }
    numbers
}

/// `taken` with the number of each node in `n`, whose addresses are gone once `n` is.
pub(crate) fn by_number(n: &Node<'_>, taken: Vec<Taken>) -> Vec<Taken> {
    let address = |taken: &Taken| match taken {
        Taken::Node(at) => Some(*at),
        Taken::Number(_) | Taken::Copy { .. } => None,
    };
    let numbers = numbers_of(n, &taken.iter().filter_map(address).collect());
    let of = |taken| match taken {
        Taken::Node(at) => numbers.get(&at).copied().map(Taken::Number),
        other => Some(other),
    };
    taken.into_iter().filter_map(of).collect()
}

/// Gives each copy in `taken` that stands in `n`, the node a renderer got, its number there.
pub(crate) fn number_copies(n: &owned::Node, taken: &mut [Taken]) {
    let address = |taken: &Taken| match taken {
        Taken::Copy { at, .. } => Some(*at),
        Taken::Node(_) | Taken::Number(_) => None,
    };
    let numbers = numbers_of(n, &taken.iter().filter_map(address).collect());
    for taken in taken {
        if let Taken::Copy { at, number, .. } = taken {
            *number = numbers.get(at).copied();
        }
    }
}

/// The keys and values of a node.
type Pairs<'n> = [(&'n str, &'n str)];

fn pairs_of<'n>(n: &'n Node<'_>) -> &'n Pairs<'n> {
    n.attrs().map_or(&[][..], |attrs| attrs.key_values)
}

/// The numbers in `n` of the copies in `taken`, each with its rank there. A copy without a number, or whose number is
/// another node in `n`, stands for the next node with its keys and values in document order, `n` among them for
/// `with_own`.
fn copy_numbers(n: &Node<'_>, taken: &[Taken], with_own: bool) -> AddrMap<usize, usize> {
    let mut read = HashSet::new();
    let mut placed = AddrMap::default();
    let mut copies: BTreeMap<usize, Vec<(&str, &str)>> = BTreeMap::new();
    for (rank, taken) in taken.iter().enumerate() {
        if let Taken::Copy { at, keys, number } = taken {
            let pairs = keys.iter().map(|(key, value)| (key.as_str(), value.as_str()));
            let pairs: Vec<_> = pairs.collect();
            if read.insert((*at, pairs.clone())) {
                placed.extend(number.map(|number| (number, rank)));
                copies.insert(rank, pairs);
            }
        }
    }
    let mut numbers = AddrMap::default();
    let mut left = placed.len();
    if left > 0 {
        numbered(n, |number, node| {
            if let Some(rank) = placed.get(&number) {
                left -= 1;
                if copies.get(rank).is_some_and(|pairs| pairs == pairs_of(node)) {
                    copies.remove(rank);
                    numbers.insert(number, *rank);
                }
            }
            left > 0
        });
    }
    if !copies.is_empty() {
        equal_numbers(n, copies, with_own, &mut numbers);
    }
    numbers
}

/// Adds the first nodes with the keys and values of `copies` that `numbers` has no rank for.
fn equal_numbers(
    n: &Node<'_>,
    copies: BTreeMap<usize, Vec<(&str, &str)>>,
    with_own: bool,
    numbers: &mut AddrMap<usize, usize>,
) {
    let wanted = numbers.len() + copies.len();
    let mut ranks: HashMap<_, VecDeque<usize>> = HashMap::new();
    for (rank, pairs) in copies {
        ranks.entry(pairs).or_default().push_back(rank);
    }
    numbered(n, |number, node| {
        if (number == 0 && !with_own) || numbers.contains_key(&number) {
            return true;
        }
        let rank = ranks.get_mut(pairs_of(node)).and_then(VecDeque::pop_front);
        numbers.extend(rank.map(|rank| (number, rank)));
        numbers.len() < wanted
    });
}

/// `n` and the nodes it holds that stand in `taken`, each once, in its order.
fn taken_nodes<'n, 'a>(n: &'n Node<'a>, taken: &[Taken], with_own: bool) -> Vec<&'n Node<'a>> {
    let mut addresses = AddrMap::default();
    let mut numbers = copy_numbers(n, taken, with_own);
    for (rank, taken) in taken.iter().enumerate() {
        match taken {
            Taken::Node(at) => {
                addresses.entry(*at).or_insert(rank);
            }
            Taken::Number(number) => {
                numbers.entry(*number).or_insert(rank);
            }
            Taken::Copy { .. } => {}
        }
    }
    let wanted = addresses.len() + numbers.len();
    let mut found = Vec::new();
    if wanted > 0 {
        numbered(n, |number, node| {
            let rank = addresses.get(&addr(node)).or_else(|| numbers.get(&number));
            found.extend(rank.map(|rank| (*rank, node)));
            found.len() < wanted
        });
    }
    found.sort_unstable_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, node)| node).collect()
}

/// Where the key of a loss stands in the source.
struct Written {
    pos: Option<Pos>,
    own: OwnSource,
    file: Option<String>,
}

/// The number of losses of each kind, to go back to.
pub(super) struct LossMark {
    losses: usize,
    extensions: usize,
    destinations: usize,
    raws: usize,
    includes: usize,
    carriers: usize,
    profiles: usize,
}

impl<'r> Renderer<'r, '_> {
    /// The filter for the element that carries the attributes of `n`, whose losses it reports.
    pub(super) fn filter_of(&mut self, n: &Node<'_>) -> Filter<'r> {
        // The figure around a captioned block carries its attributes.
        if self.caption_inner != Some(addr(n)) {
            self.authored_losses(n);
        }
        self.filter()
    }

    /// Reports the reserved keys and denied values of `n`, whose attributes are written here.
    pub(super) fn authored_losses(&mut self, n: &Node<'_>) {
        let keys = n.attrs().map_or(&[][..], |attrs| attrs.key_values);
        for (index, (key, value)) in keys.iter().enumerate() {
            self.authored_key(n, index, key, value);
        }
    }

    fn authored_key(&mut self, n: &Node<'_>, index: usize, key: &str, value: &str) {
        self.carrier(n, key, value, None);
        self.denied_key(n, index, key, value);
    }

    /// The reserved keys of `n` alone: the output of a renderer reports a denied value itself.
    pub(super) fn carrier_losses_of(&mut self, n: &Node<'_>) {
        for (key, value) in n.attrs().map_or(&[][..], |attrs| attrs.key_values) {
            self.carrier(n, key, value, None);
        }
    }

    /// [`Renderer::filter_of`] for the reference `n`, whose element also carries the attributes of its
    /// definition and of the paragraph of a block image. A use supplies the path of a key of its
    /// definition, which supplies the range (C2-W-138).
    pub(super) fn merged_filter(
        &mut self,
        n: &Node<'_>,
        paragraph: Option<&Node<'_>>,
        definition: Option<&LinkDefinition<'_>>,
        merged: Option<&Merged<'_>>,
    ) -> Filter<'r> {
        let keys = merged.map_or(&[][..], |merged| &merged.key_values);
        let origins = merged.map_or(&[][..], |merged| &merged.origins);
        for ((key, value), origin) in keys.iter().zip(origins) {
            match (*origin, paragraph) {
                (KeyOrigin::Definition, _) => self.definition_key(n, key, value, definition),
                (KeyOrigin::Paragraph(index), Some(paragraph)) => {
                    self.authored_key(paragraph, index, key, value);
                }
                (KeyOrigin::Own(index) | KeyOrigin::Paragraph(index), _) => {
                    self.authored_key(n, index, key, value);
                }
            }
        }
        self.filter()
    }

    /// The reserved keys of `n`, then of the nodes it holds, as the tabs of a tab set, whose attributes its renderer took.
    /// `reports_own` is false where another element took those of `n`.
    pub(super) fn renderer_carriers(
        &mut self,
        n: &Node<'_>,
        hooked: &Hooked<'_, '_>,
        reports_own: bool,
    ) {
        let nodes = taken_nodes(n, &hooked.carriers, reports_own);
        let (own, held): (Vec<_>, Vec<_>) = nodes.into_iter().partition(|node| addr(node) == addr(n));
        for node in own.into_iter().filter(|_| reports_own).chain(held) {
            self.carrier_losses_of(node);
        }
    }

    /// The reserved keys of what a table holds and no element carries: its columns and the short form of its caption.
    pub(super) fn unwritten_carriers(&mut self, table: &Table<'_>) {
        for column in &*table.columns {
            self.carrier_losses_of(column);
        }
        let Some(Node::Caption(caption)) = table.caption.as_deref() else {
            return;
        };
        let mut pending: Vec<_> = caption.short.iter().flat_map(|short| short.iter()).rev().collect();
        while let Some(node) = pending.pop() {
            self.carrier_losses_of(node);
            let start = pending.len();
            pending.extend(all_slots(node));
            if let Some(held) = pending.get_mut(start..) {
                held.reverse();
            }
        }
    }

    fn carrier(
        &mut self,
        node: &Node<'_>,
        key: &str,
        value: &str,
        definition: Option<&LinkDefinition<'_>>,
    ) {
        if !reserved(key) {
            return;
        }
        let written = match definition {
            Some(definition) => Written {
                pos: definition.pos,
                own: OwnSource::leaf(definition.pos.as_ref()),
                file: definition.file.map(str::to_owned),
            },
            None => Written {
                pos: node.pos().copied(),
                own: OwnSource::of(node),
                file: self.file_of(node.pos()),
            },
        };
        self.losses.push("carrier-attribute-dropped");
        self.carrier_losses.push(CarrierLoss {
            key: key.to_string(),
            pos: written.pos,
            value: value.to_string(),
            own: written.own,
            is_definition: definition.is_some(),
            file: written.file,
            site: Some(addr(node)),
            path: None,
        });
    }

    /// A key that the element of `n` takes from its definition.
    fn definition_key(
        &mut self,
        n: &Node<'_>,
        key: &str,
        value: &str,
        definition: Option<&LinkDefinition<'_>>,
    ) {
        self.carrier(n, key, value, definition);
        let Some(definition) = definition.filter(|_| self.is_denied(key, value)) else {
            return;
        };
        self.losses.push("destination-denied");
        self.destination_losses.push(DestinationLoss {
            image: false,
            origin: DestinationOrigin::DefinitionAttribute(value.to_owned()),
            pos: definition.pos,
            file: definition.file.map(str::to_owned),
            site: Some((addr(n), destination::DestinationField::WholeNode)),
            path: None,
        });
    }

    fn is_denied(&self, key: &str, value: &str) -> bool {
        !url::filter_value_in(key, value, None).is_empty()
            && url::filter_value_in(key, value, Some(&self.opts.url_policy)).is_empty()
    }

    fn denied_key(&mut self, node: &Node<'_>, index: usize, key: &str, value: &str) {
        if self.is_denied(key, value) {
            self.losses.push("destination-denied");
            self.destination_losses.push(DestinationLoss {
                image: false,
                origin: DestinationOrigin::Attribute(value.to_owned()),
                pos: node.pos().copied(),
                file: self.file_of(node.pos()),
                site: Some((addr(node), destination::DestinationField::Attribute(index))),
                path: None,
            });
        }
    }

    pub(super) fn loss_mark(&self) -> LossMark {
        LossMark {
            losses: self.losses.len(),
            extensions: self.extension_losses.len(),
            destinations: self.destination_losses.len(),
            raws: self.raw_losses.len(),
            includes: self.include_losses.len(),
            carriers: self.carrier_losses.len(),
            profiles: self.profile_losses.len(),
        }
    }

    /// Takes back every loss reported since `mark`.
    pub(super) fn rewind_losses(&mut self, mark: &LossMark) {
        self.losses.truncate(mark.losses);
        self.extension_losses.truncate(mark.extensions);
        self.destination_losses.truncate(mark.destinations);
        self.raw_losses.truncate(mark.raws);
        self.include_losses.truncate(mark.includes);
        self.carrier_losses.truncate(mark.carriers);
        self.profile_losses.truncate(mark.profiles);
    }
}
