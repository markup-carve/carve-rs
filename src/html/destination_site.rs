//! A generated social destination belongs to the whole node (C2-W-138).

use std::fmt;

pub(crate) enum DestinationField {
    WholeNode,
    Href,
    Src,
    Attribute(usize),
}

impl fmt::Display for DestinationField {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WholeNode => Ok(()),
            Self::Href => out.write_str("/href"),
            Self::Src => out.write_str("/src"),
            Self::Attribute(index) => write!(out, "/attrs/keyValues/{index}/1"),
        }
    }
}

pub(crate) struct DestinationLoss {
    pub image: bool,
    pub attribute: bool,
    pub pos: Option<crate::ast::Pos>,
    pub value: String,
    pub file: Option<String>,
    pub site: Option<(usize, DestinationField)>,
    /// The tree path of `site` (C2-A-173), set once the render is done.
    pub path: Option<String>,
}

impl DestinationLoss {
    pub(crate) fn whole_node(&self) -> bool {
        matches!(self.site, Some((_, DestinationField::WholeNode)))
    }
}
