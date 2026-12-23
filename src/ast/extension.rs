//! The typed fields of `block_extension` and `inline_extension` (C2-X-038):
//! `slots`, `source` and `payload` in both tree families. `props` stays a
//! JSON object, since prop values are free JSON.

use super::Node;
use crate::owned_str::Texts;
use serde::ser::{SerializeMap, Serializer};
use serde_json::Value;

/// `source.form` of an extension node: the authored construct it was claimed from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum ExtensionForm {
    /// A fenced code block of a language word.
    Fence,
    /// A div of a source name (the word after the colon run).
    Div,
    /// An unqualified inline extension `:name[...]`.
    Inline,
    /// A leaf extension line `::name[...]` (C2-B-238).
    Leaf,
}

impl ExtensionForm {
    /// The value the schema spells.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Div => "div",
            Self::Fence => "fence",
            Self::Leaf => "leaf",
            Self::Inline => "inline",
        }
    }

    /// The form the schema spells `name`.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "div" => Self::Div,
            "fence" => Self::Fence,
            "leaf" => Self::Leaf,
            "inline" => Self::Inline,
            _ => return None,
        })
    }
}

/// One named slot of an arena extension node. A node keeps its slots sorted
/// by name, the order of the JSON object.
#[derive(Debug, PartialEq)]
#[non_exhaustive]
pub struct ExtensionSlot<'a> {
    /// The slot name.
    pub name: &'a str,
    /// The nodes of the slot.
    pub nodes: &'a mut [Node<'a>],
}

/// The slot `name` of `slots`.
pub(crate) fn slot<'r, 'a>(slots: &'r [ExtensionSlot<'a>], name: &str) -> Option<&'r [Node<'a>]> {
    slots.iter().find(|s| s.name == name).map(|s| &*s.nodes)
}

/// The slots each extension of a document declares, in order.
#[derive(Default)]
pub(crate) struct DeclaredSlots(Vec<crate::api::ExtensionDeclaration>);

impl DeclaredSlots {
    /// The declarations of the `extensions` field of a document.
    pub(crate) fn of<'de, D: serde::Deserializer<'de>>(extensions: Option<D>) -> Self {
        let declared = extensions.and_then(|e| serde::Deserialize::deserialize(e).ok());
        Self(declared.unwrap_or_default())
    }

    /// C2-X-020: the slot names of a node of `extension` in the order a walker visits them.
    pub(crate) fn ordered<'s>(
        &self,
        extension: &str,
        names: impl Iterator<Item = &'s str>,
    ) -> Vec<&'s str> {
        let mut names: Vec<_> = names.collect();
        if names.len() > 1
            && let Some(declared) = self.0.iter().find(|d| d.name == extension)
        {
            let place = |name: &str| declared.slots.iter().position(|slot| slot == name);
            names.sort_by_key(|name| place(name).unwrap_or(usize::MAX));
        }
        names
    }
}

macro_rules! slot_accessors {
    ($($ty:ident),*) => {$(
        impl super::owned::$ty {
            /// The nodes of slot `name`.
            #[must_use]
            pub fn slot(&self, name: &str) -> Option<&super::owned::Children> {
                self.slots.as_ref()?.get(name)
            }
        }
    )*};
}

slot_accessors!(BlockExtension, InlineExtension);

/// `source` of an arena extension node (C2-X-040).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ExtensionSource<'a> {
    /// `body`.
    pub body: &'a str,
    /// `form`.
    pub form: ExtensionForm,
    /// `groupLabel`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_label: Option<&'a str>,
    /// `name`.
    pub name: &'a str,
    /// `title`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<&'a str>,
}

impl ExtensionSource<'_> {
    pub(crate) fn owned_with(&self, t: &Texts<'_>) -> owned::ExtensionSource {
        owned::ExtensionSource {
            form: self.form,
            name: t.str(self.name),
            body: t.str(self.body),
            title: self.title.map(|s| t.str(s)),
            group_label: self.group_label.map(|s| t.str(s)),
        }
    }
}

/// One `payload` entry of an arena extension node.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[non_exhaustive]
pub struct ExtensionPayload<'a> {
    /// `format`: a media type.
    pub format: &'a str,
    /// `value`.
    pub value: &'a Value,
}

/// `serialize_with` of the arena `slots` field: a JSON object of node lists.
#[allow(clippy::ref_option)] // the signature serde's `serialize_with` calls
pub(crate) fn serialize_slots<S: Serializer>(
    slots: &Option<&mut [ExtensionSlot<'_>]>,
    s: S,
) -> Result<S::Ok, S::Error> {
    let slots: &[ExtensionSlot<'_>] = slots.as_deref().unwrap_or_default();
    let mut map = s.serialize_map(Some(slots.len()))?;
    for slot in slots {
        map.serialize_entry(slot.name, &*slot.nodes)?;
    }
    map.end()
}

pub(crate) fn slots_owned(slots: &[ExtensionSlot<'_>], t: &Texts<'_>) -> owned::ExtensionSlots {
    owned::ExtensionSlots(
        slots
            .iter()
            .map(|s| owned::ExtensionSlot {
                name: t.str(s.name),
                nodes: super::owned_nodes(s.nodes, t),
            })
            .collect(),
    )
}

pub(crate) fn payloads_owned(
    payload: &[ExtensionPayload<'_>],
    t: &Texts<'_>,
) -> Vec<owned::ExtensionPayload> {
    payload
        .iter()
        .map(|p| owned::ExtensionPayload {
            format: t.str(p.format),
            value: p.value.clone(),
        })
        .collect()
}

pub(crate) fn payloads_in_arena<'a>(
    payload: &[owned::ExtensionPayload],
    a: &'a crate::Arena,
) -> &'a [ExtensionPayload<'a>] {
    a.slice(payload.iter().map(|p| ExtensionPayload {
        format: a.str(&p.format),
        value: a.value(&p.value),
    }))
}

/// The owned counterparts, exported from [`crate::ast::owned`].
pub mod owned {
    use super::ExtensionForm;
    use super::Value;
    use crate::ast::owned::{Children, Str};

    /// One named slot of an owned extension node. Its name is read-only:
    /// [`ExtensionSlots`] keeps its slots sorted by name.
    #[derive(Debug, Clone, Default, PartialEq)]
    #[non_exhaustive]
    pub struct ExtensionSlot {
        pub(crate) name: Str,
        /// The nodes of the slot.
        pub nodes: Children,
    }

    impl ExtensionSlot {
        /// The slot name.
        #[must_use]
        pub fn name(&self) -> &str {
            &self.name
        }
    }

    /// The `slots` of an extension node: named node lists, sorted by name,
    /// each name once (C2-X-038).
    ///
    /// ```
    /// use carve::api::ast::{Children, ExtensionSlots};
    /// let mut slots = ExtensionSlots::new();
    /// slots.insert("body", Children::new());
    /// slots.insert("title", Children::new());
    /// assert_eq!(slots.names().collect::<Vec<_>>(), ["body", "title"]);
    /// assert!(slots.get("body").is_some());
    /// ```
    #[derive(Debug, Clone, Default, PartialEq)]
    pub struct ExtensionSlots(pub(crate) Vec<ExtensionSlot>);

    impl ExtensionSlots {
        /// No slots.
        #[must_use]
        pub fn new() -> Self {
            Self::default()
        }

        /// The nodes of slot `name`.
        #[must_use]
        pub fn get(&self, name: &str) -> Option<&Children> {
            self.find(name).ok().and_then(|i| self.0.get(i)).map(|s| &s.nodes)
        }

        /// The nodes of slot `name`, mutable.
        pub fn get_mut(&mut self, name: &str) -> Option<&mut Children> {
            let at = self.find(name).ok()?;
            self.0.get_mut(at).map(|s| &mut s.nodes)
        }

        /// Sets slot `name`, returning the nodes it replaced.
        pub fn insert(&mut self, name: impl Into<Str>, nodes: impl Into<Children>) -> Option<Children> {
            let name = name.into();
            match self.find(&name) {
                Ok(at) => self.0.get_mut(at).map(|s| std::mem::replace(&mut s.nodes, nodes.into())),
                Err(at) => {
                    self.0.insert(at, ExtensionSlot { name, nodes: nodes.into() });
                    None
                }
            }
        }

        /// Removes slot `name`, returning its nodes.
        pub fn remove(&mut self, name: &str) -> Option<Children> {
            let at = self.find(name).ok()?;
            Some(self.0.remove(at).nodes)
        }

        /// The slot names in order.
        pub fn names(&self) -> impl Iterator<Item = &str> {
            self.0.iter().map(|s| s.name.as_str())
        }

        /// The slots in order.
        pub fn iter(&self) -> std::slice::Iter<'_, ExtensionSlot> {
            self.0.iter()
        }

        /// The slots in order, mutable; only their nodes can change.
        pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut ExtensionSlot> {
            self.0.iter_mut()
        }

        /// The number of slots.
        #[must_use]
        pub fn len(&self) -> usize {
            self.0.len()
        }

        /// Whether there are no slots.
        #[must_use]
        pub fn is_empty(&self) -> bool {
            self.0.is_empty()
        }

        fn find(&self, name: &str) -> Result<usize, usize> {
            self.0.binary_search_by(|s| s.name.as_str().cmp(name))
        }

        pub(crate) fn in_arena<'a>(
            &self,
            a: &'a crate::Arena,
        ) -> &'a mut [super::ExtensionSlot<'a>] {
            a.slice(self.0.iter().map(|s| super::ExtensionSlot {
                name: a.str(&s.name),
                nodes: a.nodes_from(&s.nodes),
            }))
        }
    }

    impl<N: Into<Str>, C: Into<Children>> FromIterator<(N, C)> for ExtensionSlots {
        fn from_iter<I: IntoIterator<Item = (N, C)>>(iter: I) -> Self {
            let mut slots = Self::new();
            for (name, nodes) in iter {
                slots.insert(name, nodes);
            }
            slots
        }
    }

    impl<'s> IntoIterator for &'s ExtensionSlots {
        type Item = &'s ExtensionSlot;
        type IntoIter = std::slice::Iter<'s, ExtensionSlot>;

        fn into_iter(self) -> Self::IntoIter {
            self.0.iter()
        }
    }

    impl IntoIterator for ExtensionSlots {
        type Item = ExtensionSlot;
        type IntoIter = std::vec::IntoIter<ExtensionSlot>;

        fn into_iter(self) -> Self::IntoIter {
            self.0.into_iter()
        }
    }

    /// `source` of an owned extension node (C2-X-040): the authored construct
    /// the writer writes back.
    #[derive(Debug, Clone, PartialEq, Eq)]
    #[non_exhaustive]
    pub struct ExtensionSource {
        /// `form`.
        pub form: ExtensionForm,
        /// `name`.
        pub name: Str,
        /// `body`.
        pub body: Str,
        /// `title`.
        pub title: Option<Str>,
        /// `groupLabel`.
        pub group_label: Option<Str>,
    }

    impl ExtensionSource {
        /// A source without a title or group label.
        #[must_use]
        pub fn new(form: ExtensionForm, name: impl Into<Str>, body: impl Into<Str>) -> Self {
            Self {
                form,
                name: name.into(),
                body: body.into(),
                title: None,
                group_label: None,
            }
        }

        pub(crate) fn in_arena<'a>(&self, a: &'a crate::Arena) -> super::ExtensionSource<'a> {
            super::ExtensionSource {
                form: self.form,
                name: a.str(&self.name),
                body: a.str(&self.body),
                title: self.title.as_deref().map(|s| a.str(s)),
                group_label: self.group_label.as_deref().map(|s| a.str(s)),
            }
        }
    }

    /// One `payload` entry of an owned extension node: a value in a media type.
    #[derive(Debug, Clone, PartialEq)]
    #[non_exhaustive]
    pub struct ExtensionPayload {
        /// `format`: a media type.
        pub format: Str,
        /// `value`.
        pub value: Value,
    }

    impl ExtensionPayload {
        /// A payload entry.
        #[must_use]
        pub fn new(format: impl Into<Str>, value: Value) -> Self {
            Self {
                format: format.into(),
                value,
            }
        }
    }
}
