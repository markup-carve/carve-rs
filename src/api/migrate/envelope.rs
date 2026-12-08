//! The envelope a migration returns for an envelope input.

/// The 3.0 envelope of a migrated envelope input (C2-A-012): the tree, its
/// declarations and the envelope members the tree does not carry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeEnvelope {
    json: String,
}

impl TreeEnvelope {
    pub(super) const fn new(json: String) -> Self {
        Self { json }
    }

    /// The JSON text of the envelope.
    #[must_use]
    pub fn json(&self) -> &str {
        &self.json
    }
}
