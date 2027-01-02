//! The mark a heading transform leaves on a link it froze (C2-H-177), which a later transform and the render read.
//! A host transform passes it through tree JSON, whose reader replaces a NUL, so another control ends its name.

use crate::ast::LinkRefForm;
use serde_json::{Map, Value};

/// The extensions that freeze links; a mark under another `data` key is the content of a host.
const OWNERS: [&str; 2] = [HEADING_NUMBERS, HEADING_PERMALINKS];
pub(crate) const HEADING_NUMBERS: &str = "carve.headingNumbers";
pub(crate) const HEADING_PERMALINKS: &str = "carve.headingPermalinks";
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
    /// The mark in the `data` of a link. A frozen link has lost its `key`, so a link with one has no mark.
    pub(crate) fn of(key: Option<&str>, data: Option<&'v Value>) -> Option<Self> {
        let data = data.filter(|_| key.is_none())?;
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
            "f" => LinkRefForm::Full,
            _ => return None,
        };
        Some(Self::Reference { form, key })
    }

    /// Puts the mark in the `data` of a link for `owner`, in the place of any mark it holds.
    pub(crate) fn store(self, owner: &str, data: &mut Map<String, Value>) {
        data.retain(|key, value| {
            !(OWNERS.contains(&key.as_str()) && value.as_str().and_then(FrozenUse::parse).is_some())
        });
        data.insert(owner.into(), self.mark().into());
    }

    fn mark(self) -> String {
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

#[cfg(test)]
mod tests {
    use super::{FrozenUse, HEADING_NUMBERS, HEADING_PERMALINKS};
    use serde_json::{Map, Value, json};

    #[test]
    fn a_second_mark_takes_the_place_of_the_first() {
        let mut data = Map::new();
        data.insert("ex.note".into(), json!("kept"));
        FrozenUse::Xref { key: "Z" }.store(HEADING_NUMBERS, &mut data);
        FrozenUse::Xref { key: "A" }.store(HEADING_PERMALINKS, &mut data);
        let data = Value::Object(data);
        assert_eq!(
            data,
            json!({"ex.note": "kept", HEADING_PERMALINKS: "heading-xref\u{1f}A"})
        );
        assert!(matches!(
            FrozenUse::of(None, Some(&data)),
            Some(FrozenUse::Xref { key: "A" })
        ));
    }

    #[test]
    fn an_unknown_form_is_no_mark() {
        for form in ["", "q", "F", "\u{e9}", "\u{1f}"] {
            let malformed = json!(format!("heading-reference\u{1f}{form}"));
            let mut data = Map::new();
            data.insert(HEADING_NUMBERS.into(), malformed.clone());
            assert!(FrozenUse::of(None, Some(&Value::Object(data.clone()))).is_none());
            FrozenUse::Xref { key: "A" }.store(HEADING_PERMALINKS, &mut data);
            assert_eq!(data.get(HEADING_NUMBERS), Some(&malformed));
        }
    }
}
