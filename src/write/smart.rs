//! The source spelling of a smart punctuation node.

use super::node::{N, s};

pub(super) fn source(node: N<'_>) -> &str {
    s(node, "source").unwrap_or("")
}
