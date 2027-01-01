//! The engine's own JSON form of the owned tree. The public owned types carry
//! no serde impls, so `decode_tree` and `encode_tree` stay the only public
//! JSON boundary (C2-A-188, C2-A-217); engine code reads and writes owned
//! nodes through [`Ser`] and [`De`].

use super::{
    Attrs, Children, Document, ExtensionPayload, ExtensionSlot, ExtensionSlots, ExtensionSource, Marker, Node,
    Pos, Task,
};
use crate::ast::deep::{IN_PARTS, Key, Leaving, List, Lists, lists, steps};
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

/// The JSON form of the tree.
pub(crate) fn arena_to_value(doc: &crate::ast::Document<'_>) -> serde_json::Result<serde_json::Value> {
    if IN_PARTS {
        in_parts(doc.children, |nodes| serde_json::to_value(nodes), || serde_json::to_value(doc))
    } else {
        serde_json::to_value(doc)
    }
}

/// The JSON form of the owned tree.
pub(crate) fn owned_to_value(doc: &Document) -> serde_json::Result<serde_json::Value> {
    if IN_PARTS {
        in_parts(&doc.children, to_value, || to_value(doc))
    } else {
        to_value(doc)
    }
}

/// The JSON form of a node that may hold a chain of includes.
pub(crate) fn node_to_value(node: &Node) -> serde_json::Result<serde_json::Value> {
    if IN_PARTS {
        node_in_parts(node)
    } else {
        to_value(node)
    }
}

pub(in crate::ast) fn node_in_parts(node: &Node) -> serde_json::Result<serde_json::Value> {
    let lists = lists(std::slice::from_ref(node));
    if lists.is_empty() {
        return to_value(node);
    }
    let _leaving = Leaving::over(&lists);
    let mut list = list_in_parts(&lists, to_value)?;
    Ok(list.get_mut(0).map(serde_json::Value::take).unwrap_or_default())
}

pub(in crate::ast) fn in_parts<N: Lists>(
    children: &[N],
    list: impl Fn(&[N]) -> serde_json::Result<serde_json::Value>,
    document: impl FnOnce() -> serde_json::Result<serde_json::Value>,
) -> serde_json::Result<serde_json::Value> {
    let lists = lists(children);
    if lists.is_empty() {
        return document();
    }
    let _leaving = Leaving::over(&lists);
    let children = list_in_parts(&lists, list)?;
    let mut document = document()?;
    if let Some(place) = document.get_mut("children") {
        *place = children;
    }
    Ok(document)
}

/// The value of the first list with all it holds. Runs while the parts are left out of the values around them.
fn list_in_parts<N>(
    lists: &[List<'_, N>],
    list: impl Fn(&[N]) -> serde_json::Result<serde_json::Value>,
) -> serde_json::Result<serde_json::Value> {
    let mut values: Vec<serde_json::Value> = Vec::with_capacity(lists.len());
    for part in lists {
        values.push(if part.is_part() {
            list(part.nodes)?
        } else {
            serde_json::Value::Null
        });
    }
    for number in (1..lists.len()).rev() {
        if lists.get(number).is_some_and(List::is_part)
            && let Some(value) = values.get_mut(number).map(serde_json::Value::take)
            && let Some(place) = place(lists, &mut values, number)
        {
            *place = value;
        }
    }
    Ok(values.first_mut().map(serde_json::Value::take).unwrap_or_default())
}

/// Where the list `number` stands in the value of the part around it.
fn place<'v, N>(lists: &[List<'_, N>], values: &'v mut [serde_json::Value], number: usize) -> Option<&'v mut serde_json::Value> {
    let (part, steps) = steps(lists, number)?;
    let mut value = values.get_mut(part)?;
    for (at, key) in steps {
        let node = value.get_mut(at)?;
        value = match key {
            Key::Children => node.get_mut("children"),
            Key::Whole(key) => node.get_mut(key),
            Key::Slot(name) => node.get_mut("slots")?.get_mut(name),
        }?;
    }
    Some(value)
}

/// `serde_json::from_value` into an owned value.
pub fn from_value<T: Wire>(v: serde_json::Value) -> Result<T, serde_json::Error> {
    serde_json::from_value::<De<T>>(v).map(|d| d.0)
}

/// The document of a tree in JSON form. Its nodes are read from a list of open nodes, so a level of the tree takes
/// none of the stack, which the host sizes on WASM.
pub(crate) fn document_from_value(mut v: serde_json::Value) -> Result<Document, serde_json::Error> {
    let children = v.get_mut("children").map_or_else(Vec::new, take_items);
    let mut document = from_value::<Document>(v)?;
    if !children.is_empty() {
        document.children = nodes_from(children)?;
    }
    Ok(document)
}

/// A node that may hold a chain of includes.
pub(crate) fn node_from_value(v: serde_json::Value) -> Result<Node, serde_json::Error> {
    nodes_from(vec![v])?.pop().ok_or_else(|| serde::de::Error::custom("no node"))
}

/// A node list of a node that is read apart from the other fields.
enum Place {
    Children,
    Fallback,
    Slot(String),
}

impl Place {
    fn fill(&self, node: &mut Node, nodes: Children) {
        let place = match (self, node) {
            (Self::Children, node) => node.children_mut(),
            (Self::Fallback, Node::BlockExtension(n)) => Some(&mut n.fallback),
            (Self::Fallback, Node::InlineExtension(n)) => n.fallback.as_mut(),
            (Self::Slot(name), Node::BlockExtension(n)) => {
                n.slots.as_mut().and_then(|slots| slots.get_mut(name))
            }
            (Self::Slot(name), Node::InlineExtension(n)) => {
                n.slots.as_mut().and_then(|slots| slots.get_mut(name))
            }
            _ => None,
        };
        if let Some(place) = place {
            *place = nodes;
        }
    }
}

/// A list with the nodes read so far and the values still to read.
struct Reading {
    nodes: Children,
    values: std::vec::IntoIter<serde_json::Value>,
}

impl Reading {
    fn new(values: Vec<serde_json::Value>) -> Self {
        Self {
            nodes: Children::with_capacity(values.len()),
            values: values.into_iter(),
        }
    }
}

/// A node list that may hold a chain of includes.
pub(crate) fn nodes_from(values: Vec<serde_json::Value>) -> Result<Children, serde_json::Error> {
    let mut list = Reading::new(values);
    let mut open = Vec::new();
    loop {
        let (node, mut lists) = if let Some(mut value) = list.values.next() {
            let lists = take_lists(&mut value);
            (from_value::<Node>(value)?, lists)
        } else if let Some((mut node, lists, place, outer)) = open.pop() {
            Place::fill(&place, &mut node, std::mem::replace(&mut list, outer).nodes);
            (node, lists)
        } else {
            return Ok(list.nodes);
        };
        if let Some((place, values)) = lists.pop() {
            let outer = std::mem::replace(&mut list, Reading::new(values));
            open.push((node, lists, place, outer));
        } else {
            list.nodes.push(node);
        }
    }
}

/// Takes the values out of an array and leaves it empty.
fn take_items(v: &mut serde_json::Value) -> Vec<serde_json::Value> {
    v.as_array_mut().map(std::mem::take).unwrap_or_default()
}

/// The node lists of a node with values, taken out of `v`, the last one first.
fn take_lists(v: &mut serde_json::Value) -> Vec<(Place, Vec<serde_json::Value>)> {
    let mut lists = Vec::new();
    let Some(fields) = v.as_object_mut() else {
        return lists;
    };
    if let Some(slots) = fields.get_mut("slots").and_then(|v| v.as_object_mut()) {
        for (name, list) in slots.iter_mut().rev() {
            lists.push((Place::Slot(name.clone()), take_items(list)));
        }
    }
    for (key, place) in [("fallback", Place::Fallback), ("children", Place::Children)] {
        if let Some(list) = fields.get_mut(key) {
            lists.push((place, take_items(list)));
        }
    }
    lists.retain(|(_, values)| !values.is_empty());
    lists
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
        if crate::ast::deep::left_out(self.as_ptr().addr()) {
            return s.serialize_seq(Some(0))?.end();
        }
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
