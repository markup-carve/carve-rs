//! The error of the tree reader.

use crate::api::TreeErrorReason;

/// `CarveTreeError`: a refused supplied tree (C2-A-188), with the fields of
/// its row of `data/errors.json` (C2-T-080).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TreeError {
    /// RFC 6901 pointer to the refused node or field, empty for the whole value.
    pub path: String,
    /// Why the tree was refused.
    pub reason: TreeErrorReason,
    /// Engine prose.
    pub message: String,
}

impl TreeError {
    pub(crate) fn new(path: &str, reason: TreeErrorReason, message: impl Into<String>) -> Self {
        Self {
            path: path.to_string(),
            reason,
            message: message.into(),
        }
    }

    /// Text that is no JSON value.
    pub(crate) fn json(message: impl Into<String>) -> Self {
        Self::new("", TreeErrorReason::JsonSyntax, message)
    }
}

impl std::fmt::Display for TreeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let at = if self.path.is_empty() { "/" } else { &self.path };
        write!(f, "{at}: {}", self.message)
    }
}

impl std::error::Error for TreeError {}
