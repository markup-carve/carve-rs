//! A read-only view of the arena tree with the `serde_json::Value` read API the
//! lint rules and the writer use. Keys, entry order and null handling follow the tree's serde
//! output (`build.rs` generates the node lookups), so a rule reads exactly what
//! it read from `serde_json::to_value` of the tree, without building that copy.

use crate::ast::{
    Attrs, Document, ExtensionPayload, ExtensionSlot, ExtensionSource, Marker, Node, Pos, Task,
};
use crate::shared_value::Value as Imp;
use serde_json::Value;

/// `value[key]`. A node object holds a few keys, which a scan finds faster
/// than the map's ordered search; `type` sorts near the end.
pub(crate) fn json_field<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    let map = value.as_object()?;
    if map.len() > 16 {
        return map.get(key);
    }
    let found = if key == "type" {
        map.iter().rev().find(|(k, _)| k.as_str() == key)
    } else {
        map.iter().find(|(k, _)| k.as_str() == key)
    };
    found.map(|(_, v)| v)
}

/// Whether an object at or below `value` satisfies `hit`. One pass over each
/// object's entries feeds `read` and descends; scalars are not visited.
pub(crate) fn json_any<'a, S: Default>(
    value: &'a Value,
    read: &impl Fn(&mut S, &str, &'a Value),
    hit: &impl Fn(&S) -> bool,
) -> bool {
    match value {
        Value::Array(items) => items
            .iter()
            .any(|v| holds_objects(v) && json_any(v, read, hit)),
        Value::Object(map) => {
            let mut state = S::default();
            for (key, v) in map {
                read(&mut state, key, v);
                if holds_objects(v) && json_any(v, read, hit) {
                    return true;
                }
            }
            hit(&state)
        }
        _ => false,
    }
}

const fn holds_objects(value: &Value) -> bool {
    matches!(value, Value::Array(_) | Value::Object(_))
}

/// Whether the `value` of a `text` object at or below `value` satisfies `hit`.
pub(crate) fn json_any_text(value: &Value, hit: &impl Fn(&str) -> bool) -> bool {
    json_any(
        value,
        &|(text, found): &mut (bool, Option<&str>), key, v| match key {
            "type" => *text = v.as_str() == Some("text"),
            "value" => *found = v.as_str(),
            _ => {}
        },
        &|(text, found)| *text && found.is_some_and(hit),
    )
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum V<'a> {
    Null,
    Doc(&'a Document<'a>),
    Node(&'a Node<'a>),
    Nodes(&'a [Node<'a>]),
    Str(&'a str),
    Int(i64),
    #[cfg_attr(not(test), allow(dead_code))]
    Num(f64),
    Bool(bool),
    Strs(&'a [&'a str]),
    Pos(&'a Pos),
    Segments(&'a [Pos]),
    Attrs(&'a Attrs<'a>),
    Pairs(&'a [(&'a str, &'a str)]),
    Pair(&'a (&'a str, &'a str)),
    Marker(&'a Marker<'a>),
    Task(&'a Task<'a>),
    Json(&'a Value),
    /// An extension node's `slots`: an object of node lists.
    Slots(&'a [ExtensionSlot<'a>]),
    Source(&'a ExtensionSource<'a>),
    Payload(&'a [ExtensionPayload<'a>]),
    PayloadEntry(&'a ExtensionPayload<'a>),
    /// An extension node's `props`.
    Map(&'a serde_json::Map<String, Value>),
    /// The importer's tree, read as [`V::Json`] reads the same JSON (carve-rs#5011).
    Imp(&'a Imp),
}

impl<'a> From<&'a Value> for V<'a> {
    fn from(value: &'a Value) -> Self {
        Self::Json(value)
    }
}

impl<'a> From<&'a Imp> for V<'a> {
    fn from(value: &'a Imp) -> Self {
        Self::Imp(value)
    }
}

/// The read API the writer's fast paths take from a JSON value, the same for `serde_json` and the
/// importer's tree, so each path reads both alike.
pub(crate) trait JsonTree: Sized {
    type Entries<'a>: Iterator<Item = (&'a str, &'a Self)>
    where
        Self: 'a;

    fn field(&self, key: &str) -> Option<&Self>;
    fn items(&self) -> Option<&[Self]>;
    /// The entries of an object, in key order.
    fn entries(&self) -> Option<Self::Entries<'_>>;
    fn string(&self) -> Option<&str>;
    fn boolean(&self) -> Option<bool>;
    fn view(&self) -> V<'_>;
    fn arr(items: &[Self]) -> Arr<'_>;
}

impl JsonTree for Value {
    type Entries<'a> = std::iter::Map<
        serde_json::map::Iter<'a>,
        fn((&'a String, &'a Value)) -> (&'a str, &'a Value),
    >;

    fn field(&self, key: &str) -> Option<&Self> {
        json_field(self, key)
    }

    fn items(&self) -> Option<&[Self]> {
        self.as_array().map(Vec::as_slice)
    }

    fn entries(&self) -> Option<Self::Entries<'_>> {
        let entry: for<'k> fn((&'k String, &'k Self)) -> (&'k str, &'k Self) =
            |(k, v)| (k.as_str(), v);
        self.as_object().map(|map| map.iter().map(entry))
    }

    fn string(&self) -> Option<&str> {
        self.as_str()
    }

    fn boolean(&self) -> Option<bool> {
        self.as_bool()
    }

    fn view(&self) -> V<'_> {
        V::Json(self)
    }

    fn arr(items: &[Self]) -> Arr<'_> {
        Arr::Json(items)
    }
}

impl JsonTree for Imp {
    type Entries<'a> = std::iter::Map<
        std::slice::Iter<'a, (crate::shared_value::Key, Imp)>,
        fn(&'a (crate::shared_value::Key, Imp)) -> (&'a str, &'a Imp),
    >;

    fn field(&self, key: &str) -> Option<&Self> {
        imp_field(self, key)
    }

    fn items(&self) -> Option<&[Self]> {
        self.as_array().map(Vec::as_slice)
    }

    fn entries(&self) -> Option<Self::Entries<'_>> {
        let entry: fn(&(crate::shared_value::Key, Self)) -> (&str, &Self) =
            |(k, v)| (k.as_str(), v);
        self.as_object().map(|map| map.entries().iter().map(entry))
    }

    fn string(&self) -> Option<&str> {
        self.as_str()
    }

    fn boolean(&self) -> Option<bool> {
        self.as_bool()
    }

    fn view(&self) -> V<'_> {
        V::Imp(self)
    }

    fn arr(items: &[Self]) -> Arr<'_> {
        Arr::Imp(items)
    }
}

/// [`json_field`] of an import object.
pub(crate) fn imp_field<'a>(value: &'a Imp, key: &str) -> Option<&'a Imp> {
    value.as_object()?.get(key)
}

impl<'a> From<&V<'a>> for V<'a> {
    fn from(value: &V<'a>) -> Self {
        *value
    }
}

impl<'a> V<'a> {
    /// The address of the node or value behind the view: a node's identity while the tree is borrowed.
    pub(crate) fn addr(self) -> usize {
        match self {
            Self::Doc(doc) => std::ptr::from_ref(doc).addr(),
            Self::Node(node) => std::ptr::from_ref(node).addr(),
            Self::Json(value) => std::ptr::from_ref(value).addr(),
            Self::Imp(value) => std::ptr::from_ref(value).addr(),
            Self::Nodes(items) => items.as_ptr().addr(),
            Self::Pos(pos) => std::ptr::from_ref(pos).addr(),
            Self::Attrs(attrs) => std::ptr::from_ref(attrs).addr(),
            Self::Marker(marker) => std::ptr::from_ref(marker).addr(),
            Self::Task(task) => std::ptr::from_ref(task).addr(),
            Self::Pair(pair) => std::ptr::from_ref(pair).addr(),
            Self::Strs(items) => items.as_ptr().addr(),
            Self::Segments(items) => items.as_ptr().addr(),
            Self::Pairs(items) => items.as_ptr().addr(),
            Self::Slots(_)
            | Self::Payload(_)
            | Self::Source(_)
            | Self::PayloadEntry(_)
            | Self::Map(_) => self.extension_addr(),
            Self::Null | Self::Str(_) | Self::Int(_) | Self::Num(_) | Self::Bool(_) => 0,
        }
    }

    fn extension_addr(self) -> usize {
        match self {
            Self::Slots(items) => items.as_ptr().addr(),
            Self::Payload(items) => items.as_ptr().addr(),
            Self::Source(source) => std::ptr::from_ref(source).addr(),
            Self::PayloadEntry(entry) => std::ptr::from_ref(entry).addr(),
            Self::Map(map) => std::ptr::from_ref(map).addr(),
            _ => 0,
        }
    }

    /// `serde_json` writes a non-finite float as `null`.
    pub(crate) const fn num(value: f64) -> Self {
        if value.is_finite() {
            Self::Num(value)
        } else {
            Self::Null
        }
    }

    pub(crate) fn get(self, key: &str) -> Option<Self> {
        match self {
            Self::Doc(doc) => doc.view_get(key),
            Self::Node(node) => match key {
                "type" => Some(Self::Str(node.type_name())),
                "pos" => node.pos().map(Self::Pos),
                "attrs" => node.attrs().map(Self::Attrs),
                _ => node.view_get(key),
            },
            Self::Json(value) => json_field(value, key).map(Self::Json),
            Self::Imp(value) => imp_field(value, key).map(Self::Imp),
            Self::Slots(slots) => crate::ast::extension::slot(slots, key).map(Self::Nodes),
            Self::Map(map) => map.get(key).map(Self::Json),
            Self::Pos(pos) => pos_field(pos, key).map(|n| Self::Int(i64::from(n))),
            Self::Attrs(attrs) => attrs_field(attrs, key),
            _ => self
                .value_fields()?
                .into_iter()
                .find(|(name, _)| *name == key)
                .and_then(|(_, value)| value),
        }
    }

    /// Whether a walk can meet a node below this value: positions, attrs, markers, tasks and
    /// arrays of strings, pairs or positions hold none.
    pub(crate) const fn may_hold_nodes(self) -> bool {
        matches!(
            self,
            Self::Doc(_)
                | Self::Node(_)
                | Self::Nodes(_)
                | Self::Slots(_)
                | Self::Payload(_)
                | Self::PayloadEntry(_)
                | Self::Map(_)
                | Self::Json(Value::Object(_) | Value::Array(_))
                | Self::Imp(Imp::Object(_) | Imp::Array(_))
        )
    }

    /// The keys of a position, attrs, marker or task in `serde_json` map order, with the values serde
    /// writes; absent keys are `None`, padding is an empty key.
    fn value_fields(self) -> Option<[(&'static str, Option<Self>); 6]> {
        let none: (&'static str, Option<Self>) = ("", None);
        let int = |n: u32| Some(Self::Int(i64::from(n)));
        Some(match self {
            Self::Pos(pos) => [
                ("endColumn", int(pos.end_column)),
                ("endLine", int(pos.end_line)),
                ("endOffset", int(pos.end_offset)),
                ("startColumn", int(pos.start_column)),
                ("startLine", int(pos.start_line)),
                ("startOffset", int(pos.start_offset)),
            ],
            Self::Attrs(attrs) => [
                (
                    "classes",
                    (!attrs.classes.is_empty()).then_some(Self::Strs(attrs.classes)),
                ),
                ("id", attrs.id.map(Self::Str)),
                (
                    "keyValues",
                    (!attrs.key_values.is_empty()).then_some(Self::Pairs(attrs.key_values)),
                ),
                none,
                none,
                none,
            ],
            Self::Marker(marker) => [
                ("char", marker.bullet.map(Self::Str)),
                ("delimiter", marker.delimiter.map(Self::Str)),
                ("kind", Some(Self::Str(marker.kind))),
                ("start", marker.start.map(Self::Int)),
                ("style", marker.style.map(Self::Str)),
                none,
            ],
            Self::Task(task) => [
                ("mark", Some(Self::Str(task.mark))),
                none,
                none,
                none,
                none,
                none,
            ],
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

    /// `value["type"]`, read off a parsed node without a key lookup.
    pub(crate) fn ty(self) -> Self {
        match self {
            Self::Node(node) => Self::Str(node.type_name()),
            Self::Doc(_) => Self::Str("document"),
            _ => self.at("type"),
        }
    }

    /// `value.get("pos")`, read off a parsed node without a key lookup.
    pub(crate) fn pos(self) -> Option<Self> {
        match self {
            Self::Node(node) => node.pos().map(Self::Pos),
            Self::Doc(doc) => doc.pos.as_ref().map(Self::Pos),
            _ => self.get("pos"),
        }
    }

    /// The start and end offsets of `pos`.
    pub(crate) fn offsets(self) -> Option<(usize, usize)> {
        match self.pos()? {
            Self::Pos(pos) => Some((pos.start(), pos.end())),
            pos => Some((
                usize::try_from(pos.at("startOffset").as_u64()?).ok()?,
                usize::try_from(pos.at("endOffset").as_u64()?).ok()?,
            )),
        }
    }

    /// `value[i]` of an array: the item, or null.
    pub(crate) fn item(self, at: usize) -> Self {
        self.as_array()
            .and_then(|items| items.get(at))
            .unwrap_or(Self::Null)
    }

    /// `value[key]`: the field, or null.
    pub(crate) fn at(self, key: &str) -> Self {
        self.get(key).unwrap_or(Self::Null)
    }

    /// The value at a `/`-separated path of keys and decimal indices.
    pub(crate) fn lookup(mut self, path: &str) -> Option<Self> {
        for part in path.strip_prefix('/')?.split('/') {
            self = if let Some(items) = self.as_array() {
                items.get(part.parse::<usize>().ok()?)?
            } else {
                self.get(part)?
            };
        }
        Some(self)
    }

    /// [`Self::lookup`], or null.
    pub(crate) fn field(self, path: &str) -> Self {
        self.lookup(path).unwrap_or(Self::Null)
    }

    pub(crate) fn as_array(self) -> Option<Arr<'a>> {
        match self {
            Self::Nodes(nodes) => Some(Arr::Nodes(nodes)),
            Self::Strs(strs) => Some(Arr::Strs(strs)),
            Self::Segments(segments) => Some(Arr::Segments(segments)),
            Self::Pairs(pairs) => Some(Arr::Pairs(pairs)),
            Self::Pair(pair) => Some(Arr::Pair(pair)),
            Self::Payload(items) => Some(Arr::Payload(items)),
            Self::Json(Value::Array(items)) => Some(Arr::Json(items)),
            Self::Imp(Imp::Array(items)) => Some(Arr::Imp(items)),
            _ => None,
        }
    }

    pub(crate) fn as_str(self) -> Option<&'a str> {
        match self {
            Self::Str(text) => Some(text),
            Self::Json(value) => value.as_str(),
            Self::Imp(value) => value.as_str(),
            _ => None,
        }
    }

    pub(crate) fn as_u64(self) -> Option<u64> {
        match self {
            Self::Int(n) => u64::try_from(n).ok(),
            Self::Json(value) => value.as_u64(),
            Self::Imp(value) => value.as_u64(),
            _ => None,
        }
    }

    pub(crate) fn as_i64(self) -> Option<i64> {
        match self {
            Self::Int(n) => Some(n),
            Self::Json(value) => value.as_i64(),
            Self::Imp(value) => value.as_i64(),
            _ => None,
        }
    }

    /// The number as `serde_json::Number::as_f64` reads it.
    pub(crate) fn as_f64(self) -> Option<f64> {
        match self {
            #[allow(clippy::cast_precision_loss)]
            Self::Int(n) => Some(n as f64),
            Self::Num(n) => Some(n),
            Self::Json(Value::Number(n)) | Self::Imp(Imp::Number(n)) => n.as_f64(),
            _ => None,
        }
    }

    pub(crate) const fn is_number(self) -> bool {
        matches!(
            self,
            Self::Int(_) | Self::Num(_) | Self::Json(Value::Number(_)) | Self::Imp(Imp::Number(_))
        )
    }

    pub(crate) const fn is_null(self) -> bool {
        matches!(
            self,
            Self::Null | Self::Json(Value::Null) | Self::Imp(Imp::Null)
        )
    }

    /// The JSON value the view reads, built.
    pub(crate) fn to_value(self) -> Value {
        if let Self::Json(json) = self {
            return json.clone();
        }
        if let Self::Imp(value) = self {
            return value.to_json();
        }
        if let Some(items) = self.as_array() {
            return Value::Array(items.iter().map(Self::to_value).collect());
        }
        if self.is_object() {
            let mut map = serde_json::Map::new();
            self.each(&mut |key, child| {
                map.insert(key.to_string(), child.to_value());
            });
            return Value::Object(map);
        }
        match self {
            Self::Str(text) => Value::String(text.to_string()),
            Self::Int(n) => Value::from(n),
            Self::Num(n) => Value::from(n),
            Self::Bool(b) => Value::Bool(b),
            _ => Value::Null,
        }
    }

    pub(crate) fn as_bool(self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(b),
            Self::Json(value) => value.as_bool(),
            Self::Imp(value) => value.as_bool(),
            _ => None,
        }
    }

    pub(crate) const fn is_object(self) -> bool {
        matches!(
            self,
            Self::Doc(_)
                | Self::Node(_)
                | Self::Pos(_)
                | Self::Attrs(_)
                | Self::Marker(_)
                | Self::Task(_)
                | Self::Slots(_)
                | Self::Source(_)
                | Self::PayloadEntry(_)
                | Self::Map(_)
                | Self::Json(Value::Object(_))
                | Self::Imp(Imp::Object(_))
        )
    }

    pub(crate) fn is_array(self) -> bool {
        self.as_array().is_some()
    }

    /// An object or an array: a value a tree walk descends into.
    pub(crate) fn is_container(self) -> bool {
        self.is_object() || self.is_array()
    }

    /// Calls `f` with each key and value of an object, in `serde_json` map order.
    pub(crate) fn each(self, f: &mut dyn FnMut(&'a str, Self)) {
        match self {
            Self::Doc(doc) => doc.view_each(f),
            Self::Node(node) => node.view_each(f),
            Self::Json(Value::Object(map)) | Self::Map(map) => {
                for (key, value) in map {
                    f(key, Self::Json(value));
                }
            }
            Self::Slots(slots) => {
                for slot in slots {
                    f(slot.name, Self::Nodes(slot.nodes));
                }
            }
            Self::Imp(Imp::Object(map)) => {
                for (key, value) in map.iter() {
                    f(key.as_str(), Self::Imp(value));
                }
            }
            _ => {
                for (key, value) in self.value_fields().into_iter().flatten() {
                    if let Some(value) = value {
                        f(key, value);
                    }
                }
            }
        }
    }
}

fn attrs_field<'a>(attrs: &'a Attrs<'a>, key: &str) -> Option<V<'a>> {
    match key {
        "classes" => (!attrs.classes.is_empty()).then_some(V::Strs(attrs.classes)),
        "id" => attrs.id.map(V::Str),
        "keyValues" => (!attrs.key_values.is_empty()).then_some(V::Pairs(attrs.key_values)),
        _ => None,
    }
}

fn pos_field(pos: &Pos, key: &str) -> Option<u32> {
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

/// The JSON text of the value, as `serde_json::Value` displays it.
impl std::fmt::Display for V<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.to_value().fmt(f)
    }
}

impl PartialEq<&str> for V<'_> {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == Some(*other)
    }
}

/// An array of the tree.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Arr<'a> {
    Nodes(&'a [Node<'a>]),
    Strs(&'a [&'a str]),
    Segments(&'a [Pos]),
    Pairs(&'a [(&'a str, &'a str)]),
    Pair(&'a (&'a str, &'a str)),
    Payload(&'a [ExtensionPayload<'a>]),
    Json(&'a [Value]),
    Imp(&'a [Imp]),
}

impl<'a> Arr<'a> {
    pub(crate) const fn empty() -> Self {
        Self::Json(&[])
    }

    pub(crate) const fn len(self) -> usize {
        match self {
            Self::Nodes(items) => items.len(),
            Self::Strs(items) => items.len(),
            Self::Segments(items) => items.len(),
            Self::Pairs(items) => items.len(),
            Self::Pair(_) => 2,
            Self::Payload(items) => items.len(),
            Self::Json(items) => items.len(),
            Self::Imp(items) => items.len(),
        }
    }

    pub(crate) const fn is_empty(self) -> bool {
        self.len() == 0
    }

    pub(crate) fn get(self, at: usize) -> Option<V<'a>> {
        match self {
            Self::Nodes(items) => items.get(at).map(V::Node),
            Self::Strs(items) => items.get(at).map(|s| V::Str(s)),
            Self::Segments(items) => items.get(at).map(V::Pos),
            Self::Pairs(items) => items.get(at).map(V::Pair),
            Self::Pair((key, value)) => match at {
                0 => Some(V::Str(key)),
                1 => Some(V::Str(value)),
                _ => None,
            },
            Self::Payload(items) => items.get(at).map(V::PayloadEntry),
            Self::Json(items) => items.get(at).map(V::Json),
            Self::Imp(items) => items.get(at).map(V::Imp),
        }
    }

    /// The only item.
    pub(crate) fn single(self) -> Option<V<'a>> {
        if self.len() == 1 { self.first() } else { None }
    }

    pub(crate) fn first(self) -> Option<V<'a>> {
        self.get(0)
    }

    pub(crate) fn last(self) -> Option<V<'a>> {
        self.len().checked_sub(1).and_then(|at| self.get(at))
    }

    /// The items `start..end`, or `None` where the range is out of bounds.
    pub(crate) fn slice(self, start: usize, end: usize) -> Option<Self> {
        let range = start..end;
        Some(match self {
            Self::Nodes(items) => Self::Nodes(items.get(range)?),
            Self::Strs(items) => Self::Strs(items.get(range)?),
            Self::Segments(items) => Self::Segments(items.get(range)?),
            Self::Pairs(items) => Self::Pairs(items.get(range)?),
            Self::Pair(_) => (range == (0..2)).then_some(self)?,
            _ => return self.slice_values(range),
        })
    }

    /// [`Self::slice`] of the arrays that hold free JSON.
    fn slice_values(self, range: std::ops::Range<usize>) -> Option<Self> {
        Some(match self {
            Self::Payload(items) => Self::Payload(items.get(range)?),
            Self::Json(items) => Self::Json(items.get(range)?),
            Self::Imp(items) => Self::Imp(items.get(range)?),
            _ => return None,
        })
    }

    /// The items from `start` on.
    pub(crate) fn from(self, start: usize) -> Self {
        self.slice(start, self.len()).unwrap_or_else(Self::empty)
    }

    /// The array of the one node `node`, as a slot that holds one node reads.
    pub(crate) fn one(node: V<'a>) -> Option<Self> {
        match node {
            V::Node(node) => Some(Self::Nodes(std::slice::from_ref(node))),
            V::Json(value) => Some(Self::Json(std::slice::from_ref(value))),
            V::Imp(value) => Some(Self::Imp(std::slice::from_ref(value))),
            _ => None,
        }
    }

    pub(crate) const fn iter(self) -> ArrIter<'a> {
        ArrIter {
            arr: self,
            front: 0,
            back: self.len(),
        }
    }
}

impl<'a> IntoIterator for Arr<'a> {
    type Item = V<'a>;
    type IntoIter = ArrIter<'a>;

    fn into_iter(self) -> ArrIter<'a> {
        self.iter()
    }
}

#[derive(Clone)]
pub(crate) struct ArrIter<'a> {
    arr: Arr<'a>,
    front: usize,
    back: usize,
}

impl<'a> Iterator for ArrIter<'a> {
    type Item = V<'a>;

    fn next(&mut self) -> Option<V<'a>> {
        if self.front >= self.back {
            return None;
        }
        self.front += 1;
        self.arr.get(self.front - 1)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.back - self.front;
        (n, Some(n))
    }
}

impl DoubleEndedIterator for ArrIter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.front >= self.back {
            return None;
        }
        self.back -= 1;
        self.arr.get(self.back)
    }
}

impl ExactSizeIterator for ArrIter<'_> {}

#[cfg(test)]
mod tests {
    use super::V;
    use serde_json::{Map, Value, json};

    #[test]
    fn json_any_text_reads_text_values_at_any_depth() {
        let tree = json!({"type": "doc", "children": [
            {"type": "para", "children": [{"type": "code", "value": "c "}]},
            {"type": "para", "children": [[{"type": "text", "value": "a "}]]},
        ]});
        assert!(super::json_any_text(&tree, &|t| t.ends_with(' ')));
        assert!(!super::json_any_text(&tree, &|t| t.starts_with('c')));
        let nested = json!({"type": "note", "value": {"type": "text", "value": "x"}});
        assert!(super::json_any_text(&nested, &|t| t == "x"));
    }

    fn to_json(value: V<'_>) -> Value {
        if let Some(items) = value.as_array() {
            return Value::Array(items.iter().map(to_json).collect());
        }
        if value.is_object() {
            let mut map = Map::new();
            value.each(&mut |key, child| {
                let json = to_json(child);
                assert_eq!(value.get(key).map(to_json).as_ref(), Some(&json), "{key}");
                map.insert(key.to_string(), json);
            });
            return Value::Object(map);
        }
        match value {
            V::Str(text) => Value::String(text.to_string()),
            V::Int(n) => Value::from(n),
            V::Num(n) => Value::from(n),
            V::Bool(b) => Value::Bool(b),
            V::Json(json) => json.clone(),
            _ => Value::Null,
        }
    }

    #[test]
    fn view_reads_what_serde_writes() {
        let cases: Value =
            serde_json::from_str(include_str!("../tests/data/lint-cases.json")).unwrap_or_default();
        let mut inputs: Vec<String> = cases
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|case| [case["trigger"].as_str(), case["near"].as_str()])
            .flatten()
            .map(str::to_string)
            .collect();
        inputs.push(
            "---\ntitle: x\n---\n\n{#t .c k=v}\n|= a |= b |\n| *x* {-2-} | `c` |\n\n- [x] one\n- [ ] two\n\n3) a\n4) b\n\n\
             Text[^n] and </#t> [r][] <https://x.y> $`m`\n\n[r]: /u\n[^n]: note\n\n::: note\nbody\n:::\n"
                .to_string(),
        );
        for input in &inputs {
            let (checked, _) = crate::with_lint_tree(
                input,
                &crate::Options::default(),
                &crate::Options::default(),
                true,
                |tree, _| {
                    assert_eq!(
                        tree.map(to_json),
                        crate::tree_json_value(input, &crate::Options::default()),
                        "{input}"
                    );
                    tree.is_some()
                },
            );
            assert!(checked, "{input}");
        }
        assert!(inputs.len() > 100);
    }
}
