//! The engine's own JSON form of the owned tree. The public owned types carry
//! no serde impls, so `decode_tree` and `encode_tree` stay the only public
//! JSON boundary (C2-A-188, C2-A-217); engine code reads and writes owned
//! nodes through [`Ser`] and [`De`].

use super::{
    Attrs, Children, ExtensionPayload, ExtensionSlot, ExtensionSlots, ExtensionSource, Marker, Node,
    Pos, Task,
};
use serde::ser::SerializeMap;
use serde::de::MapAccess;
use serde::de::{Deserialize, Deserializer, SeqAccess, Visitor};
use serde::ser::{Serialize, SerializeSeq, Serializer};
use std::fmt;
use std::marker::PhantomData;

/// Writes a value in its wire form.
pub trait WireSer {
    fn ser<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error>;
}

/// Reads a value from its wire form.
pub trait Wire: WireSer + Sized {
    fn de<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error>;
}

/// A borrowed value that serializes in its wire form.
pub struct Ser<'a, T: ?Sized>(pub &'a T);

impl<T: WireSer + ?Sized> Serialize for Ser<'_, T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.ser(s)
    }
}

/// A value read from its wire form.
pub struct De<T>(pub T);

impl<'de, T: Wire> Deserialize<'de> for De<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        T::de(d).map(De)
    }
}

/// `serialize_with` and `with` target for a field in wire form.
pub fn serialize<T: WireSer + ?Sized, S: Serializer>(v: &T, s: S) -> Result<S::Ok, S::Error> {
    v.ser(s)
}

/// `deserialize_with` and `with` target for a field in wire form.
pub fn deserialize<'de, T: Wire, D: Deserializer<'de>>(d: D) -> Result<T, D::Error> {
    T::de(d)
}

/// `serde_json::to_value` of an owned value.
pub fn to_value<T: WireSer + ?Sized>(v: &T) -> Result<serde_json::Value, serde_json::Error> {
    serde_json::to_value(Ser(v))
}

/// `serde_json::from_value` into an owned value.
pub fn from_value<T: Wire>(v: serde_json::Value) -> Result<T, serde_json::Error> {
    serde_json::from_value::<De<T>>(v).map(|d| d.0)
}

impl<T: WireSer + ?Sized> WireSer for &T {
    fn ser<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        (**self).ser(s)
    }
}

impl<T: WireSer + ?Sized> WireSer for Box<T> {
    fn ser<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        (**self).ser(s)
    }
}

impl<T: Wire> Wire for Box<T> {
    fn de<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        T::de(d).map(Box::new)
    }
}

impl<T: WireSer> WireSer for Option<T> {
    fn ser<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Some(v) => s.serialize_some(&Ser(v)),
            None => s.serialize_none(),
        }
    }
}

impl<T: Wire> Wire for Option<T> {
    fn de<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Option::<De<T>>::deserialize(d).map(|v| v.map(|v| v.0))
    }
}

impl<T: WireSer> WireSer for [T] {
    fn ser<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut seq = s.serialize_seq(Some(self.len()))?;
        for v in self {
            seq.serialize_element(&Ser(v))?;
        }
        seq.end()
    }
}

impl<T: WireSer> WireSer for Vec<T> {
    fn ser<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.as_slice().ser(s)
    }
}

impl<T: Wire> Wire for Vec<T> {
    fn de<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_seq(SeqOf(Vec::with_capacity, Vec::push, PhantomData))
    }
}

impl Wire for Box<[Pos]> {
    fn de<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Vec::<Pos>::de(d).map(Vec::into_boxed_slice)
    }
}

impl WireSer for Children {
    fn ser<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.as_slice().ser(s)
    }
}

impl Wire for Children {
    fn de<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_seq(SeqOf(Children::with_capacity, Children::push, PhantomData))
    }
}

/// Reads a sequence of wire values into a collection made with a capacity.
struct SeqOf<F, P, T>(F, P, PhantomData<T>);

impl<'de, C, T, F, P> Visitor<'de> for SeqOf<F, P, T>
where
    T: Wire,
    F: FnOnce(usize) -> C,
    P: Fn(&mut C, T),
{
    type Value = C;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a sequence")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<C, A::Error> {
        let mut out = (self.0)(seq.size_hint().unwrap_or(0).min(4096));
        while let Some(De(v)) = seq.next_element::<De<T>>()? {
            (self.1)(&mut out, v);
        }
        Ok(out)
    }
}

impl WireSer for Node {
    fn ser<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        super::generated::NodeWire::serialize(self, s)
    }
}

impl Wire for Node {
    fn de<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        super::node_de::deserialize(d)
    }
}

/// A wire impl through a serde `remote` mirror.
macro_rules! remote {
    ($($ty:ty => $mirror:ty),* $(,)?) => {$(
        impl $crate::ast::owned::WireSer for $ty {
            fn ser<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                <$mirror>::serialize(self, s)
            }
        }

        impl $crate::ast::owned::Wire for $ty {
            fn de<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                <$mirror>::deserialize(d)
            }
        }
    )*};
}
pub(crate) use remote;

remote!(
    Attrs => AttrsWire,
    Marker => MarkerWire,
    Task => TaskWire,
    Pos => PosWire,
    ExtensionSource => ExtensionSourceWire,
    ExtensionPayload => ExtensionPayloadWire,
);

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(remote = "Attrs", deny_unknown_fields)]
struct AttrsWire {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    classes: Vec<String>,
    #[serde(rename = "keyValues", default, skip_serializing_if = "Vec::is_empty")]
    key_values: Vec<(String, String)>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(remote = "Marker", deny_unknown_fields)]
struct MarkerWire {
    kind: String,
    #[serde(rename = "char", default, skip_serializing_if = "Option::is_none")]
    bullet: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    style: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    delimiter: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    start: Option<i64>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(remote = "Task", deny_unknown_fields)]
struct TaskWire {
    mark: String,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(remote = "Pos", rename_all = "camelCase")]
struct PosWire {
    start_line: u32,
    end_line: u32,
    start_column: u32,
    end_column: u32,
    start_offset: u32,
    end_offset: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file: Option<super::Str>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(remote = "ExtensionSource", rename_all = "camelCase", deny_unknown_fields)]
struct ExtensionSourceWire {
    body: super::Str,
    form: crate::ast::ExtensionForm,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    group_label: Option<super::Str>,
    name: super::Str,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    title: Option<super::Str>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(remote = "ExtensionPayload", deny_unknown_fields)]
struct ExtensionPayloadWire {
    format: super::Str,
    value: serde_json::Value,
}

impl WireSer for ExtensionSlots {
    fn ser<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(self.len()))?;
        for slot in self {
            map.serialize_entry(slot.name.as_str(), &Ser(&slot.nodes))?;
        }
        map.end()
    }
}

impl Wire for ExtensionSlots {
    fn de<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_map(SlotsVisitor)
    }
}

/// Reads `slots` as a JSON object reads: a repeated name keeps its last list.
struct SlotsVisitor;

impl<'de> Visitor<'de> for SlotsVisitor {
    type Value = ExtensionSlots;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a map of node lists")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<ExtensionSlots, A::Error> {
        let mut slots: Vec<ExtensionSlot> = Vec::new();
        while let Some(name) = map.next_key::<super::Str>()? {
            let De(nodes) = map.next_value::<De<Children>>()?;
            slots.push(ExtensionSlot { name, nodes });
        }
        Ok(slots.into_iter().map(|s| (s.name, s.nodes)).collect())
    }
}

// Arena values have passed the reader or were built by the parser. The render
// view's transient origin is removed before decoding its owned AST copy.
pub(crate) fn typed_from<T, S>(value: &S) -> T
where
    T: serde::de::DeserializeOwned + Default,
    S: serde::Serialize + ?Sized,
{
    let mut json = serde_json::to_value(value).unwrap_or_default();
    strip_transient_origins(&mut json);
    serde_json::from_value(json).unwrap_or_default()
}

fn strip_transient_origins(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(fields) => {
            if fields
                .get("type")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|name| super::Node::tag_index(name).is_some())
            {
                fields.remove("origin");
            }
            for (key, child) in fields {
                if matches!(key.as_str(), "data" | "props" | "payload" | "source" | "attrs") {
                    continue;
                }
                strip_transient_origins(child);
            }
        }
        serde_json::Value::Array(items) => {
            for child in items {
                strip_transient_origins(child);
            }
        }
        _ => {}
    }
}

// Tree walkers keep this internal JSON round trip within validated AST fields.
pub(crate) fn with_typed_json_mut<T, F>(value: &mut T, f: F)
where
    T: serde::Serialize + serde::de::DeserializeOwned,
    F: FnOnce(&mut serde_json::Value),
{
    let Ok(mut json) = serde_json::to_value(&*value) else {
        return;
    };
    f(&mut json);
    if let Ok(updated) = serde_json::from_value(json) {
        *value = updated;
    }
}

// Every public field type below has a total serializer to the AST wire shape.
pub(crate) fn typed_to_arena_json<'a, T: Serialize + ?Sized>(
    arena: &'a crate::Arena,
    value: &T,
) -> &'a serde_json::Value {
    arena.json(serde_json::to_value(value).unwrap_or_default())
}
