//! Reserved attributes and denied destinations (C2-H-116), reported where the render writes the
//! attributes of a node (C2-H-205).
use super::attrs::Filter;
use super::ext_output::{Hooked, Taken};
use super::inline::{KeyOrigin, Merged};
use super::{
    CarrierLoss, DestinationLoss, DestinationOrigin, Node, OwnSource, Renderer, attrs, destination,
    url,
};
use crate::ast::Pos;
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

/// The nodes of `taken` in `n` and what it holds, by address.
fn taken_nodes<'n, 'a>(n: &'n Node<'a>, taken: &[Taken]) -> AddrMap<usize, &'n Node<'a>> {
    let wanted: AddrSet<usize> = taken
        .iter()
        .filter_map(|taken| match taken {
            Taken::Node(at) => Some(*at),
            Taken::Keys(_) => None,
        })
        .collect();
    let mut found = AddrMap::default();
    let mut pending = vec![n];
    while let Some(node) = pending.pop().filter(|_| found.len() < wanted.len()) {
        if wanted.contains(&addr(node)) {
            found.insert(addr(node), node);
        }
        pending.extend(all_slots(node));
    }
    found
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

    /// The reserved keys of the nodes whose attributes the renderer of `n` took.
    pub(super) fn renderer_carriers(&mut self, n: &Node<'_>, hooked: &Hooked<'_, '_>) {
        let nodes = taken_nodes(n, &hooked.carriers);
        for taken in &hooked.carriers {
            match taken {
                Taken::Node(at) => {
                    if let Some(node) = nodes.get(at) {
                        self.carrier_losses_of(node);
                    }
                }
                Taken::Keys(keys) if has_keys(n, keys) => self.carrier_losses_of(n),
                Taken::Keys(_) => {}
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
