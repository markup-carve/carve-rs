//! Reserved attributes and denied destinations (C2-H-116), reported where the render writes the
//! attributes of a node (C2-H-205).
use super::attrs::Filter;
use super::ext_output::{Hooked, Taken};
use super::inline::{KeyOrigin, Merged};
use super::{
    CarrierLoss, DestinationLoss, DestinationOrigin, Node, OwnSource, Renderer, attrs, destination,
    url,
};
use crate::ast::{Pos, Table};
use crate::hash::{AddrMap, AddrSet};
use crate::resolve::files::LinkDefinition;
use crate::resolve::order::{addr, all_slots};

/// Whether a `roundtrip` render reserves `key`, in any letter case.
pub(crate) fn reserved(key: &str) -> bool {
    attrs::RESERVED
        .iter()
        .any(|name| name.eq_ignore_ascii_case(key))
}

/// Whether the keys and values of `n` are `keys`.
fn has_keys(n: &Node<'_>, keys: &[(String, String)]) -> bool {
    let own = n.attrs().map_or(&[][..], |attrs| attrs.key_values);
    let pairs = keys.iter().map(|(key, value)| (key.as_str(), value.as_str()));
    own.iter().copied().eq(pairs)
}

/// Visits `n` and what it holds, each with its number, until `visit` gives false. A copy of `n` has the same numbers.
fn numbered<'n, 'a>(n: &'n Node<'a>, mut visit: impl FnMut(usize, &'n Node<'a>) -> bool) {
    let mut pending = vec![n];
    let mut number = 0;
    while let Some(node) = pending.pop() {
        if !visit(number, node) {
            return;
        }
        number += 1;
        pending.extend(all_slots(node));
    }
}

/// `taken` with the number of each node in `n`, whose addresses are gone once `n` is.
pub(crate) fn by_number(n: &Node<'_>, taken: Vec<Taken>) -> Vec<Taken> {
    let address = |taken: &Taken| match taken {
        Taken::Node(at) => Some(*at),
        Taken::Number(_) | Taken::Keys(_) => None,
    };
    let wanted: AddrSet<usize> = taken.iter().filter_map(address).collect();
    let mut left = wanted.len();
    let mut numbers = AddrMap::default();
    if left > 0 {
        numbered(n, |number, node| {
            if wanted.contains(&addr(node)) {
                numbers.insert(addr(node), number);
                left -= 1;
            }
            left > 0
        });
    }
    let of = |taken| match taken {
        Taken::Node(at) => numbers.get(&at).copied().map(Taken::Number),
        other => Some(other),
    };
    taken.into_iter().filter_map(of).collect()
}

/// The nodes `n` holds that stand in `taken`, each once, in its order.
fn held_nodes<'n, 'a>(n: &'n Node<'a>, taken: &[Taken]) -> Vec<&'n Node<'a>> {
    let mut addresses = AddrMap::default();
    let mut numbers = AddrMap::default();
    for (rank, taken) in taken.iter().enumerate() {
        match taken {
            Taken::Node(at) if *at != addr(n) => {
                addresses.entry(*at).or_insert(rank);
            }
            Taken::Number(number) if *number > 0 => {
                numbers.entry(*number).or_insert(rank);
            }
            Taken::Node(_) | Taken::Number(_) | Taken::Keys(_) => {}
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
                (KeyOrigin::Definition, _) => self.carrier(n, key, value, definition),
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

    /// The reserved keys of `n`, once, where its renderer took its attributes.
    pub(super) fn renderer_carriers(&mut self, n: &Node<'_>, hooked: &Hooked<'_, '_>) {
        let is_own = |taken: &Taken| match taken {
            Taken::Node(at) => *at == addr(n),
            Taken::Number(number) => *number == 0,
            Taken::Keys(keys) => has_keys(n, keys),
        };
        if hooked.carriers.iter().any(is_own) {
            self.carrier_losses_of(n);
        }
    }

    /// The reserved keys of the nodes `n` holds whose attributes its renderer took, as the tabs of a tab set.
    pub(super) fn held_carriers(&mut self, n: &Node<'_>, hooked: &Hooked<'_, '_>) {
        for node in held_nodes(n, &hooked.carriers) {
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
            file: written.file,
            site: Some(addr(node)),
            path: None,
        });
    }

    fn denied_key(&mut self, node: &Node<'_>, index: usize, key: &str, value: &str) {
        if !url::filter_value_in(key, value, None).is_empty()
            && url::filter_value_in(key, value, Some(&self.opts.url_policy)).is_empty()
        {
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
