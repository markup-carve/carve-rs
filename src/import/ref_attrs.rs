//! C2-H-224, C2-H-225: the attributes a link definition merged into a reference, which a render
//! with `roundtrip` names in `data-carve-ref-attrs` so the import can give them back to the definition.

use super::Cx;
use super::attrs::{Attrs, Mapped};
use super::dom::Id;
use super::value::{Map, Value};
use std::collections::{HashMap, HashSet};

const REF_ATTRS: &str = "data-carve-ref-attrs";

/// Marks an imported link or image with the index of what its definition gave it.
pub(super) const GIVEN: &str = "__given";

/// The attributes and the language of a definition, with the carrier value that spelled them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DefinitionAttrs {
    value: String,
    attrs: Attrs,
    lang: Option<String>,
}

/// What each key's first reference named (`None` where it named nothing), and what each
/// imported reference left out of its own attributes.
#[derive(Debug, Clone, Default)]
pub(super) struct RefAttrs {
    first: HashMap<String, Option<DefinitionAttrs>>,
    given: Vec<(String, DefinitionAttrs)>,
}

/// What [`RefAttrs::mark`] took.
pub(super) struct RefAttrsMark {
    first: HashMap<String, Option<DefinitionAttrs>>,
    given: usize,
}

impl RefAttrs {
    /// The state a probe walk changes, to restore afterwards.
    pub fn mark(&self) -> RefAttrsMark {
        RefAttrsMark {
            first: self.first.clone(),
            given: self.given.len(),
        }
    }

    pub fn restore(&mut self, mark: RefAttrsMark) {
        self.first = mark.first;
        self.given.truncate(mark.given);
    }

    /// Whether any reference left attributes to its definition.
    pub fn any_given(&self) -> bool {
        !self.given.is_empty()
    }

    fn first_read(&self, key: &str) -> Option<&DefinitionAttrs> {
        self.first.get(key).and_then(Option::as_ref)
    }
}

/// C2-I-028: the value read as one whole, non-empty attribute block.
fn read_block(value: &str) -> Option<DefinitionAttrs> {
    let (block, end) = crate::attr::parse_block(value, 0)?;
    if end != value.len() || block.empty {
        return None;
    }
    Some(DefinitionAttrs {
        value: value.to_string(),
        attrs: Attrs {
            id: block.attrs.id,
            classes: block.attrs.classes,
            key_values: block.attrs.key_values,
        },
        lang: block.lang,
    })
}

/// A class the definition and the reference both give is written once (C2-H-141, C2-H-009).
fn unique_classes<'s>(classes: impl IntoIterator<Item = &'s String>) -> Vec<&'s String> {
    let mut seen = HashSet::new();
    classes.into_iter().filter(|c| seen.insert(*c)).collect()
}

/// C2-H-186: the element holds what the merge of C2-H-141 gives it with these definition attributes.
fn holds_merge(mapped: &Mapped, read: &DefinitionAttrs) -> bool {
    let classes = &mapped.attrs.classes;
    let prefix = unique_classes(&read.attrs.classes);
    if prefix
        .iter()
        .enumerate()
        .any(|(index, name)| classes.get(index) != Some(*name))
    {
        return false;
    }
    if read.attrs.id.is_some() && mapped.attrs.id.is_none() {
        return false;
    }
    read.lang.is_none() || mapped.lang.is_some() || has_language_key(&mapped.attrs)
}

/// C2-M-052: a `lang` that is no language tag, such as `en_US`, is held as a key.
fn has_language_key(attrs: &Attrs) -> bool {
    let mut names = attrs.key_values.iter().map(|(name, _)| name);
    names.any(|name| name.eq_ignore_ascii_case("lang"))
}

/// C2-H-225: a key the element does not hold, as one the render drops (C2-H-116, C2-H-161), is not the definition's.
fn held_keys(mut read: DefinitionAttrs, mapped: &Mapped) -> DefinitionAttrs {
    let names: HashSet<String> = mapped
        .attrs
        .key_values
        .iter()
        .map(|(name, _)| name.to_lowercase())
        .collect();
    let lang_held = held_language_key(&read, mapped.lang.as_deref());
    read.attrs.key_values.retain(|(name, _)| {
        let name = name.to_lowercase();
        names.contains(&name) || (lang_held && name == "lang")
    });
    read
}

/// C2-A-037: an authored `lang` key of a definition without a language part, which the element holds as its language.
fn held_language_key(read: &DefinitionAttrs, lang: Option<&str>) -> bool {
    let Some(lang) = lang else {
        return false;
    };
    read.lang.is_none()
        && read
            .attrs
            .key_values
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case("lang") && value == lang)
}

/// C2-H-225: the attributes the reference keeps beside the definition's: the definition classes
/// leave the front, and an id, a language and each key equal to the definition's leave too.
fn own_attrs(mapped: &Mapped, read: &DefinitionAttrs) -> Mapped {
    let mut own = mapped.clone();
    if (read.lang.is_some() && mapped.lang == read.lang)
        || held_language_key(read, mapped.lang.as_deref())
    {
        own.lang = None;
    }
    let element = &mapped.attrs;
    let definition = &read.attrs;
    own.attrs.id = element
        .id
        .clone()
        .filter(|id| definition.id.as_ref() != Some(id));
    let skip = unique_classes(&definition.classes).len();
    own.attrs.classes = element.classes.iter().skip(skip).cloned().collect();
    own.attrs.key_values.retain(|(name, value)| {
        // C2-H-013: the language part of a definition hides its own `lang` key.
        let hidden = read.lang.is_some() && name.eq_ignore_ascii_case("lang");
        hidden
            || !definition
                .key_values
                .iter()
                .any(|(key, given)| key.eq_ignore_ascii_case(name) && given == value)
    });
    own
}

/// C2-H-141: the attributes the element held, the definition's first; a class both give is written once.
fn merged(own: &Attrs, definition: &Attrs) -> Attrs {
    let names: HashSet<String> = own
        .key_values
        .iter()
        .map(|(name, _)| name.to_lowercase())
        .collect();
    let mut key_values: Vec<(String, String)> = definition
        .key_values
        .iter()
        .filter(|(name, _)| !names.contains(&name.to_lowercase()))
        .cloned()
        .collect();
    key_values.extend(own.key_values.iter().cloned());
    Attrs {
        id: own.id.clone().or_else(|| definition.id.clone()),
        classes: unique_classes(definition.classes.iter().chain(&own.classes))
            .into_iter()
            .cloned()
            .collect(),
        key_values,
    }
}

impl Cx {
    fn ref_attrs_fault(
        &self,
        key: &str,
        read: Option<&DefinitionAttrs>,
        mapped: &Mapped,
    ) -> Option<&'static str> {
        let Some(read) = read else {
            return Some("the value is no attribute block");
        };
        if !holds_merge(mapped, read) {
            return Some("the element does not hold the attributes of the definition");
        }
        match self.ref_attrs.first.get(key) {
            Some(None) => {
                Some("the first element of the key gives the definition other attributes")
            }
            Some(Some(first)) if first.value != read.value => {
                Some("the first element of the key gives the definition other attributes")
            }
            _ => None,
        }
    }

    /// C2-H-186, C2-H-225: the definition attributes `id` names for `key`, or `None` when it names
    /// none or the carrier is ignored. The first element of each key decides its definition's.
    fn definition_attrs(&mut self, id: Id, key: &str, mapped: &Mapped) -> Option<DefinitionAttrs> {
        let value = self.dom.attr(id, REF_ATTRS).map(str::to_string);
        let accepted = value.and_then(|value| {
            let read = read_block(&value);
            if let Some(reason) = self.ref_attrs_fault(key, read.as_ref(), mapped) {
                self.ignored_carrier(id, REF_ATTRS, reason);
                return None;
            }
            read.map(|read| held_keys(read, mapped))
        });
        self.ref_attrs
            .first
            .entry(key.to_string())
            .or_insert_with(|| accepted.clone());
        accepted
    }

    /// C2-H-186, C2-H-225: the attributes the element of a reference keeps, and the index of what
    /// the definition of its key gave it.
    pub(super) fn reference_attrs(
        &mut self,
        id: Id,
        key: Option<&str>,
        mapped: Mapped,
    ) -> (Mapped, Option<usize>) {
        let Some(key) = key else {
            self.report_stray_carrier(id);
            return (mapped, None);
        };
        if !self.dom.has(id, REF_ATTRS) && self.ref_attrs.first.contains_key(key) {
            return (mapped, None);
        }
        let Some(read) = self.definition_attrs(id, key, &mapped) else {
            return (mapped, None);
        };
        // Only what the rebuilt definition keeps leaves the element: the first element of the key decides it.
        let own = own_attrs(&mapped, self.ref_attrs.first_read(key).unwrap_or(&read));
        self.ref_attrs.given.push((key.to_string(), read));
        (own, Some(self.ref_attrs.given.len() - 1))
    }

    /// C2-H-186: the carrier on a link or image that is no reference has no key to name.
    pub(super) fn report_stray_carrier(&mut self, id: Id) {
        if self.dom.has(id, REF_ATTRS) {
            self.ignored_carrier(id, REF_ATTRS, "there is no reference key");
        }
    }

    /// C2-H-191: the rebuilt definition takes the attributes and the language its first element named.
    pub(super) fn with_definition_attrs(&self, key: &str, definition: &mut Map) {
        let Some(read) = self.ref_attrs.first_read(key) else {
            return;
        };
        if let Some(attrs) = read.attrs.to_value() {
            definition.insert("attrs".into(), attrs);
        }
        if let Some(lang) = &read.lang {
            definition.insert("lang".into(), lang.clone().into());
        }
    }

    /// C2-H-225: where no definition of a key is rebuilt (C2-H-198, or no element of the key has a
    /// destination), the attributes its carrier named stay on each reference, as without the carrier.
    pub(super) fn restore_unheld(&self, nodes: &mut [Value], kept: &HashSet<&str>) {
        for node in nodes {
            restore_value(node, &self.ref_attrs.given, kept);
        }
    }
}

fn restore_value(value: &mut Value, given: &[(String, DefinitionAttrs)], kept: &HashSet<&str>) {
    match value {
        Value::Array(items) => {
            for item in items {
                restore_value(item, given, kept);
            }
        }
        Value::Object(map) => {
            if let Some(index) = map.remove(GIVEN).and_then(|v| v.as_u64()) {
                let entry = usize::try_from(index).ok().and_then(|i| given.get(i));
                if let Some((_, read)) = entry.filter(|(key, _)| !kept.contains(key.as_str())) {
                    give_back(map, read);
                }
            }
            for child in map.values_mut() {
                restore_value(child, given, kept);
            }
        }
        _ => {}
    }
}

fn give_back(map: &mut Map, read: &DefinitionAttrs) {
    let own = Attrs::from_value(map.get("attrs"));
    if let Some(attrs) = merged(&own, &read.attrs).to_value() {
        map.insert("attrs".into(), attrs);
    }
    if !map.contains_key("lang")
        && !has_language_key(&own)
        && let Some(lang) = &read.lang
    {
        map.insert("lang".into(), lang.clone().into());
    }
}

/// A reference with an attribute block of its own can read back as a span (C2-H-185), so it is probed.
pub(super) fn own_free(own: &Mapped) -> bool {
    own.attrs.is_empty() && own.lang.is_none() && own.dir.is_none()
}

/// Records on an imported link or image what its definition gave it, for `restore_unheld`.
pub(super) fn mark_given(m: &mut Map, given: Option<usize>) {
    if let Some(index) = given {
        m.insert(GIVEN.into(), index.into());
    }
}
