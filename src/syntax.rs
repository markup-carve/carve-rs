//! Shared source predicates used before block and inline structure is built.

/// Whether a trimmed line starts a line comment rather than a comment block.
#[must_use]
pub(crate) fn comment_only(line: &str) -> bool {
    line.starts_with("%%") && !line.starts_with("%%%")
}
