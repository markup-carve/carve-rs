//! The nodes the writer reported a loss for, each with the places of its reports (C2-W-011, C2-W-117).

use crate::hash::AddrMap;

/// Where the losses of one node were reported: `None` at the node itself, or at a field it has.
pub type Places = Vec<Option<Box<str>>>;

/// The lost nodes by id. A place is reported once; two places of one node are two losses.
#[derive(Clone, Debug, Default)]
pub struct LostNodes(pub AddrMap<usize, Places>);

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
