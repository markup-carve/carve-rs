//! The value types of the view: attrs, positions and the typed fields of an
//! extension node (`slots`, `source`, `payload`).

use super::{Arr, V};
use crate::ast::{Attrs, Pos};

pub(super) fn attrs_field<'a>(attrs: &'a Attrs<'a>, key: &str) -> Option<V<'a>> {
    match key {
        "classes" => (!attrs.classes.is_empty()).then_some(V::Strs(attrs.classes)),
        "id" => attrs.id.map(V::Str),
        "keyValues" => (!attrs.key_values.is_empty()).then_some(V::Pairs(attrs.key_values)),
        _ => None,
    }
}

pub(super) fn pos_field(pos: &Pos, key: &str) -> Option<u32> {
    Some(match key {
        "startLine" => pos.start_line,
        "endLine" => pos.end_line,
        "startColumn" => pos.start_column,
        "endColumn" => pos.end_column,
        "startOffset" => pos.start_offset,
        "endOffset" => pos.end_offset,
        _ => return None,
    })
}

impl V<'_> {
    pub(super) fn extension_addr(self) -> usize {
        match self {
            Self::Slots(items) => items.as_ptr().addr(),
            Self::Payload(items) => items.as_ptr().addr(),
            Self::Source(source) => std::ptr::from_ref(source).addr(),
            Self::PayloadEntry(entry) => std::ptr::from_ref(entry).addr(),
            Self::Map(map) => std::ptr::from_ref(map).addr(),
            Self::Frame(frame) => std::ptr::from_ref(frame).addr(),
            Self::Views(items) => items.as_ptr().addr(),
            _ => 0,
        }
    }

    /// The keys of a `source` or a payload entry in `serde_json` map order,
    /// as [`V::value_fields`] gives them.
    pub(super) fn extension_fields(self) -> Option<[(&'static str, Option<Self>); 6]> {
        let none: (&'static str, Option<Self>) = ("", None);
        Some(match self {
            Self::Source(source) => [
                ("body", Some(Self::Str(source.body))),
                ("form", Some(Self::Str(source.form.as_str()))),
                ("groupLabel", source.group_label.map(Self::Str)),
                ("name", Some(Self::Str(source.name))),
                ("title", source.title.map(Self::Str)),
                none,
            ],
            Self::PayloadEntry(entry) => [
                ("format", Some(Self::Str(entry.format))),
                ("value", Some(Self::Json(entry.value))),
                none,
                none,
                none,
                none,
            ],
            _ => return None,
        })
    }
}

impl Arr<'_> {
    /// [`Arr::slice`] of the arrays that hold free JSON.
    pub(super) fn slice_values(self, range: std::ops::Range<usize>) -> Option<Self> {
        Some(match self {
            Self::Payload(items) => Self::Payload(items.get(range)?),
            Self::Json(items) => Self::Json(items.get(range)?),
            Self::Imp(items) => Self::Imp(items.get(range)?),
            Self::Views(items) => Self::Views(items.get(range)?),
            _ => return None,
        })
    }
}
