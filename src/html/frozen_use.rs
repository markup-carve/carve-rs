//! The mark a heading transform leaves on a link it froze (C2-H-177), which a later transform and the render read.
//! A host transform passes it through tree JSON, whose reader replaces a NUL, so another control ends its name.

use crate::ast::LinkRefForm;
use serde_json::Value;

/// The extensions that freeze links; a mark under another `data` key is the content of a host.
const OWNERS: [&str; 2] = ["carve.headingNumbers", "carve.headingPermalinks"];
const REFERENCE: &str = "heading-reference\u{1f}";
const XREF: &str = "heading-xref\u{1f}";

/// The source spelling of a frozen link.
#[derive(Debug, Clone, Copy)]
pub(crate) enum FrozenUse<'v> {
    /// A reference that a heading resolved.
    Reference { form: LinkRefForm, key: &'v str },
    /// A cross-reference.
    Xref { key: &'v str },
}

impl<'v> FrozenUse<'v> {
    /// The mark in the `data` of a link.
    pub(crate) fn of(data: &'v Value) -> Option<Self> {
        OWNERS
            .iter()
            .filter_map(|owner| data.get(owner)?.as_str())
            .find_map(Self::parse)
    }

    fn parse(mark: &'v str) -> Option<Self> {
        if let Some(key) = mark.strip_prefix(XREF) {
            return Some(Self::Xref { key });
        }
        let (form, key) = mark.strip_prefix(REFERENCE)?.split_at_checked(1)?;
        let form = match form {
            "c" => LinkRefForm::Collapsed,
            "s" => LinkRefForm::Shortcut,
            _ => LinkRefForm::Full,
        };
        Some(Self::Reference { form, key })
    }

    /// The `data` value that [`FrozenUse::of`] reads back.
    pub(crate) fn mark(self) -> String {
        match self {
            Self::Xref { key } => format!("{XREF}{key}"),
            Self::Reference { form, key } => {
                let form = match form {
                    LinkRefForm::Collapsed => 'c',
                    LinkRefForm::Shortcut => 's',
                    LinkRefForm::Full => 'f',
                };
                format!("{REFERENCE}{form}{key}")
            }
        }
    }
}
