//! The marks a heading transform leaves on a link it froze (C2-H-177), which the render reads back.
//! A host transform passes them through tree JSON, whose reader replaces a NUL, so they end in another control.

/// Before the form and the key of a reference that a heading resolved.
pub(crate) const REFERENCE: &str = "heading-reference\u{1f}";
/// Before the key of a cross-reference.
pub(crate) const XREF: &str = "heading-xref\u{1f}";
