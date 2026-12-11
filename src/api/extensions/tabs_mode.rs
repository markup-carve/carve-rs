//! The host mode of the standard `carve.tabs` renderer.

use crate::option_names::option_names;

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

option_names!(TabsMode, "mode", Css => "css", Aria => "aria");
