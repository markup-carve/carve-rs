//! Cached offsets and node kind for the common fields of an imported object.

use super::{Key, Value};
use crate::ast::NodeKind;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Field {
    Type,
    Children,
    Value,
    Attrs,
    Pos,
    Lang,
    Dir,
    Data,
}

impl Field {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Type => "type",
            Self::Children => "children",
            Self::Value => "value",
            Self::Attrs => "attrs",
            Self::Pos => "pos",
            Self::Lang => "lang",
            Self::Dir => "dir",
            Self::Data => "data",
        }
    }

    #[inline]
    pub(super) fn of(key: &str) -> Option<Self> {
        Some(match key {
            "type" => Self::Type,
            "children" => Self::Children,
            "value" => Self::Value,
            "attrs" => Self::Attrs,
            "pos" => Self::Pos,
            "lang" => Self::Lang,
            "dir" => Self::Dir,
            "data" => Self::Data,
            _ => return None,
        })
    }
}

/// The byte offset is enough because node objects are small; large maps use ordinary lookup.
#[derive(Clone, Copy, Debug)]
pub(super) struct Projection {
    offsets: [u8; 8],
    kind: NodeKind,
}

impl Projection {
    pub(super) fn of(entries: &[(Key, Value)]) -> Self {
        let mut offsets = [u8::MAX; 8];
        let mut kind = NodeKind::Unknown;
        for (index, (key, value)) in entries.iter().enumerate() {
            let Some(field) = Field::of(key.as_str()) else {
                continue;
            };
            if let Some(offset) = offsets.get_mut(field as usize) {
                *offset = u8::try_from(index).unwrap_or(u8::MAX);
            }
            if field == Field::Type {
                kind = NodeKind::from_name(value.as_str().unwrap_or(""));
            }
        }
        Self { offsets, kind }
    }

    #[inline]
    pub(super) fn offset(self, field: Field) -> Option<usize> {
        let at = *self.offsets.get(field as usize)?;
        (at != u8::MAX).then_some(usize::from(at))
    }

    pub(super) fn kind(self) -> NodeKind {
        self.kind
    }
}
