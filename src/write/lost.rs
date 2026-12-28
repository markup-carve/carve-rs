//! The nodes the writer reported a loss for, each with the places of its reports (C2-W-011, C2-W-117).

use super::node::{N, for_each_slot, id};
use super::state::Writer;
use crate::hash::{AddrMap, AddrSet};

/// Where the losses of one node were reported: `None` at the node itself, or at a field it has.
pub type Places = Vec<Option<Box<str>>>;

/// The lost nodes by id. A place is reported once; two places of one node are two losses.
#[derive(Clone, Debug, Default)]
pub struct LostNodes(pub AddrMap<usize, Places>);

/// The nodes reported as lost, but for a definition list that does not read back: its content is still written.
pub fn lost_nodes(w: &Writer<'_>) -> AddrSet<usize> {
    let losses = w.sp.losses.iter();
    let lost = losses.filter(|loss| loss.code == "structure-unspellable");
    lost.filter_map(|loss| loss.node)
        .filter(|node| !w.read_forms.unread.contains(node))
        .collect()
}

/// The losses and lost keys of `owner` and of the nodes at and below `nodes`: a trial write reads no others, and a
/// copy of the document's would cost the losses so far for each trial.
pub fn losses_below<'t>(
    w: &Writer<'t>,
    nodes: &[N<'t>],
    owner: Option<N<'t>>,
) -> (LostNodes, AddrMap<usize, Vec<String>>) {
    let (mut lost, mut lost_keys) = (LostNodes::default(), AddrMap::default());
    if w.sp.lost.is_empty() && w.sp.lost_keys.is_empty() {
        return (lost, lost_keys);
    }
    let mut copy = |node: N<'t>| {
        if let Some(places) = w.sp.lost.0.get(&id(node)) {
            lost.0.insert(id(node), places.clone());
        }
        if let Some(keys) = w.sp.lost_keys.get(&id(node)) {
            lost_keys.insert(id(node), keys.clone());
        }
    };
    if let Some(owner) = owner {
        copy(owner);
    }
    let mut pending = nodes.to_vec();
    while let Some(node) = pending.pop() {
        copy(node);
        for_each_slot(node, false, &mut |below, _, _| pending.extend(below.iter()));
    }
    (lost, lost_keys)
}

impl LostNodes {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether the node or one of its fields is lost.
    pub fn contains(&self, node: usize) -> bool {
        self.0.contains_key(&node)
    }

    pub fn contains_place(&self, node: usize, place: Option<&str>) -> bool {
        let places = self.0.get(&node).map(Vec::as_slice).unwrap_or_default();
        places.iter().any(|known| known.as_deref() == place)
    }

    pub fn holds_field(&self, node: usize) -> bool {
        let places = self.0.get(&node).map(Vec::as_slice).unwrap_or_default();
        places.iter().any(Option::is_some)
    }

    /// Records the loss, and returns whether it is new.
    pub fn insert(&mut self, node: usize, place: Option<&str>) -> bool {
        let is_new = !self.contains_place(node, place);
        if is_new {
            self.0.entry(node).or_default().push(place.map(Into::into));
        }
        is_new
    }

    /// Takes every loss of the node back.
    pub fn remove(&mut self, node: usize) -> Option<Places> {
        self.0.remove(&node)
    }

    /// Takes one loss of the node back.
    pub fn remove_place(&mut self, node: usize, place: Option<&str>) {
        let Some(places) = self.0.get_mut(&node) else {
            return;
        };
        places.retain(|known| known.as_deref() != place);
        if places.is_empty() {
            self.0.remove(&node);
        }
    }
}
