//! The host mode of the standard `carve.tabs` renderer.

/// The host mode of the standard tabs renderer (C2-X-043, C2-X-048, C2-X-056).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum TabsMode {
    /// Radio inputs and labels, styled by CSS.
    #[default]
    Css,
    /// ARIA tab roles.
    Aria,
}

impl TabsMode {
    /// The mode of its option spelling, `css` or `aria`.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "css" => Some(Self::Css),
            "aria" => Some(Self::Aria),
            _ => None,
        }
    }
}
