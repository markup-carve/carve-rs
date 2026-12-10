//! The importer's tree: a JSON value whose object is a sorted vector of entries with interned keys.
//! It holds what `serde_json::Value` holds, in the same key order (bytewise, as `serde_json`'s
//! `BTreeMap` without `preserve_order`), at a fraction of the footprint (carve-rs#5011).

use std::borrow::Cow;
mod de;
pub(crate) use de::{KeySeed, document as decode_document};

/// An object key; the schema's field names are static, no allocation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Key(Cow<'static, str>);

impl Key {
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    /// The key `name`, static where the importer knows it.
    pub(crate) fn of(name: &str) -> Self {
        KNOWN
            .binary_search(&name)
            .ok()
            .and_then(|at| KNOWN.get(at))
            .map_or_else(
                || Self(Cow::Owned(name.to_string())),
                |k| Self(Cow::Borrowed(k)),
            )
    }
}

/// The keys looked up on interning, sorted.
const KNOWN: [&str; 75] = [
    "abbr",
    "align",
    "alt",
    "annotation",
    "astVersion",
    "attrs",
    "base",
    "caption",
    "char",
    "children",
    "classes",
    "colspan",
    "columns",
    "data",
    "decorative",
    "delimiter",
    "dir",
    "display",
    "endColumn",
    "endLine",
    "endOffset",
    "expansion",
    "extensions",
    "form",
    "format",
    "groupLabel",
    "header",
    "href",
    "id",
    "importer",
    "key",
    "keyValues",
    "kind",
    "label",
    "lang",
    "level",
    "locator",
    "longDescription",
    "mark",
    "marker",
    "mode",
    "name",
    "namespace",
    "number",
    "ordered",
    "pairs",
    "part",
    "pos",
    "refForm",
    "required",
    "role",
    "rowspan",
    "scope",
    "slots",
    "spacing",
    "span",
    "spread",
    "src",
    "start",
    "startColumn",
    "startLine",
    "startOffset",
    "style",
    "syntax",
    "target",
    "task",
    "tight",
    "title",
    "tooltip",
    "type",
    "user",
    "valign",
    "value",
    "version",
    "width",
];

impl From<&'static str> for Key {
    fn from(name: &'static str) -> Self {
        Self(Cow::Borrowed(name))
    }
}

impl From<String> for Key {
    fn from(name: String) -> Self {
        match KNOWN.binary_search(&name.as_str()) {
            Ok(at) => KNOWN
                .get(at)
                .map_or(Self(Cow::Owned(name)), |k| Self(Cow::Borrowed(k))),
            Err(_) => Self(Cow::Owned(name)),
        }
    }
}

impl From<&String> for Key {
    fn from(name: &String) -> Self {
        Self::of(name)
    }
}

impl std::ops::Deref for Key {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl PartialEq<str> for Key {
    fn eq(&self, other: &str) -> bool {
        *self.0 == *other
    }
}

impl PartialEq<&str> for Key {
    fn eq(&self, other: &&str) -> bool {
        *self.0 == **other
    }
}

impl std::borrow::Borrow<str> for Key {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// `stored == key`. A static key is usually the same literal as the lookup's, and other keys
/// of a node mostly differ in their first byte, so few lookups reach the byte comparison.
#[inline]
fn same_key(stored: &str, key: &str) -> bool {
    stored.len() == key.len()
        && (std::ptr::eq(stored.as_ptr(), key.as_ptr())
            || (stored.as_bytes().first() == key.as_bytes().first() && stored == key))
}

/// An object: entries sorted by key, each key once.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Map(Vec<(Key, Value)>);

impl Map {
    pub(crate) const fn new() -> Self {
        Self(Vec::new())
    }

    pub(crate) fn with_capacity(n: usize) -> Self {
        Self(Vec::with_capacity(n))
    }

    /// Room for one more entry: most nodes hold two or three keys, where `Vec` would start at four.
    fn grow(&mut self) {
        if self.0.len() == self.0.capacity() {
            self.0.reserve_exact(self.0.len().max(2));
        }
    }

    fn find(&self, key: &str) -> Result<usize, usize> {
        self.0.binary_search_by(|(k, _)| k.as_str().cmp(key))
    }

    /// Sets `key`, giving back the value it replaced.
    pub(crate) fn insert(&mut self, key: Key, value: Value) -> Option<Value> {
        if self.0.last().is_none_or(|(last, _)| *last < key) {
            self.grow();
            self.0.push((key, value));
            return None;
        }
        match self.find(&key) {
            Ok(at) => self.0.get_mut(at).map(|(_, v)| std::mem::replace(v, value)),
            Err(at) => {
                self.grow();
                self.0.insert(at, (key, value));
                None
            }
        }
    }

    /// Adds `key` after any entry with the same key, for a buffer whose reader judges duplicates.
    pub(crate) fn insert_repeat(&mut self, key: Key, value: Value) {
        let at = if self.0.last().is_none_or(|(last, _)| *last <= key) {
            self.0.len()
        } else {
            self.0.partition_point(|(k, _)| *k <= key)
        };
        self.grow();
        self.0.insert(at, (key, value));
    }

    /// Appends `key`, which sorts after every key the map holds.
    pub(crate) fn push_last(&mut self, key: Key, value: Value) {
        debug_assert!(self.0.last().is_none_or(|(last, _)| *last < key));
        self.grow();
        self.0.push((key, value));
    }

    /// Removes the last entry where its key is `key`.
    pub(crate) fn remove_last(&mut self, key: &str) {
        if self.0.last().is_some_and(|(last, _)| last.as_str() == key) {
            self.0.pop();
        }
    }

    /// The index of `key`. A small map is scanned, as `view::json_field` scans a
    /// `serde_json` object: an equality test rejects on length before comparing
    /// bytes, where the binary search's ordering compares bytes at every step.
    fn position(&self, key: &str) -> Option<usize> {
        if self.0.len() > 16 {
            return self.find(key).ok();
        }
        self.0.iter().position(|(k, _)| same_key(k.as_str(), key))
    }

    pub(crate) fn get(&self, key: &str) -> Option<&Value> {
        if self.0.len() > 16 {
            return self
                .find(key)
                .ok()
                .and_then(|at| self.0.get(at))
                .map(|(_, value)| value);
        }
        // `type` sorts near the end of a node's keys.
        if key == "type" {
            return self
                .0
                .iter()
                .rev()
                .find(|(stored, _)| same_key(stored.as_str(), key))
                .map(|(_, value)| value);
        }
        for (stored, value) in &self.0 {
            if same_key(stored.as_str(), key) {
                return Some(value);
            }
        }
        None
    }

    pub(crate) fn get_mut(&mut self, key: &str) -> Option<&mut Value> {
        if self.0.len() > 16 {
            let at = self.find(key).ok()?;
            return self.0.get_mut(at).map(|(_, value)| value);
        }
        for (stored, value) in &mut self.0 {
            if same_key(stored.as_str(), key) {
                return Some(value);
            }
        }
        None
    }

    pub(crate) fn remove(&mut self, key: &str) -> Option<Value> {
        let at = self.position(key)?;
        Some(self.0.remove(at).1)
    }

    /// The value of `key`, inserted from `make` where absent.
    pub(crate) fn entry_or_insert_with(
        &mut self,
        key: Key,
        make: impl FnOnce() -> Value,
    ) -> Option<&mut Value> {
        let at = match self.find(&key) {
            Ok(at) => at,
            Err(at) => {
                self.grow();
                self.0.insert(at, (key, make()));
                at
            }
        };
        let (_, value) = self.0.get_mut(at)?;
        Some(value)
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn contains_key(&self, key: &str) -> bool {
        self.position(key).is_some()
    }

    pub(crate) fn iter(
        &self,
    ) -> impl DoubleEndedIterator<Item = (&Key, &Value)> + ExactSizeIterator {
        self.0.iter().map(|(k, v)| (k, v))
    }

    pub(crate) fn iter_mut(&mut self) -> impl DoubleEndedIterator<Item = (&Key, &mut Value)> {
        self.0.iter_mut().map(|(k, v)| (&*k, v))
    }

    pub(crate) fn values(&self) -> impl DoubleEndedIterator<Item = &Value> + ExactSizeIterator {
        self.0.iter().map(|(_, v)| v)
    }

    pub(crate) fn values_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut Value> {
        self.0.iter_mut().map(|(_, v)| v)
    }

    /// The entries, in key order.
    pub(crate) fn entries(&self) -> &[(Key, Value)] {
        &self.0
    }
}

impl IntoIterator for Map {
    type Item = (Key, Value);
    type IntoIter = std::vec::IntoIter<(Key, Value)>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<K: Into<Key>> FromIterator<(K, Value)> for Map {
    fn from_iter<I: IntoIterator<Item = (K, Value)>>(iter: I) -> Self {
        let mut map = Self::new();
        for (k, v) in iter {
            map.insert(k.into(), v);
        }
        map
    }
}

/// A JSON value of the import tree.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Value {
    #[default]
    Null,
    Bool(bool),
    Number(serde_json::Number),
    /// A node type name is borrowed from the schema, so the importer allocates no type string.
    String(Cow<'static, str>),
    Array(Vec<Value>),
    Object(Map),
}

static NULL: Value = Value::Null;

/// What indexes a value: a key of an object or a position of an array.
pub(crate) trait Index {
    fn of(self, value: &Value) -> Option<&Value>;
    fn of_mut(self, value: &mut Value) -> Option<&mut Value>;
}

impl Index for &str {
    fn of(self, value: &Value) -> Option<&Value> {
        value.as_object()?.get(self)
    }

    fn of_mut(self, value: &mut Value) -> Option<&mut Value> {
        value.as_object_mut()?.get_mut(self)
    }
}

impl Index for &&str {
    fn of(self, value: &Value) -> Option<&Value> {
        (*self).of(value)
    }

    fn of_mut(self, value: &mut Value) -> Option<&mut Value> {
        (*self).of_mut(value)
    }
}

impl Index for &String {
    fn of(self, value: &Value) -> Option<&Value> {
        self.as_str().of(value)
    }

    fn of_mut(self, value: &mut Value) -> Option<&mut Value> {
        self.as_str().of_mut(value)
    }
}

impl Index for usize {
    fn of(self, value: &Value) -> Option<&Value> {
        value.as_array()?.get(self)
    }

    fn of_mut(self, value: &mut Value) -> Option<&mut Value> {
        value.as_array_mut()?.get_mut(self)
    }
}

impl Value {
    pub(crate) fn get<I: Index>(&self, at: I) -> Option<&Self> {
        at.of(self)
    }

    pub(crate) fn get_mut<I: Index>(&mut self, at: I) -> Option<&mut Self> {
        at.of_mut(self)
    }

    pub(crate) const fn as_object(&self) -> Option<&Map> {
        match self {
            Self::Object(map) => Some(map),
            _ => None,
        }
    }

    pub(crate) const fn as_object_mut(&mut self) -> Option<&mut Map> {
        match self {
            Self::Object(map) => Some(map),
            _ => None,
        }
    }

    pub(crate) const fn as_array(&self) -> Option<&Vec<Self>> {
        match self {
            Self::Array(items) => Some(items),
            _ => None,
        }
    }

    pub(crate) const fn as_array_mut(&mut self) -> Option<&mut Vec<Self>> {
        match self {
            Self::Array(items) => Some(items),
            _ => None,
        }
    }

    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s.as_ref()),
            _ => None,
        }
    }

    pub(crate) const fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub(crate) fn as_u64(&self) -> Option<u64> {
        match self {
            Self::Number(n) => n.as_u64(),
            _ => None,
        }
    }

    pub(crate) fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Number(n) => n.as_i64(),
            _ => None,
        }
    }

    pub(crate) const fn is_string(&self) -> bool {
        matches!(self, Self::String(_))
    }

    /// Sets `key` of an object, as `value[key] = new` on a `serde_json` object.
    pub(crate) fn set(&mut self, key: &str, new: impl Into<Self>) {
        if let Self::Object(map) = self {
            map.insert(Key::of(key), new.into());
        }
    }

    /// The value, leaving `Null` in its place.
    pub(crate) fn take(&mut self) -> Self {
        std::mem::take(self)
    }

    pub(crate) const fn is_object(&self) -> bool {
        matches!(self, Self::Object(_))
    }

    pub(crate) const fn is_array(&self) -> bool {
        matches!(self, Self::Array(_))
    }

    /// The value at a JSON pointer (RFC 6901), as `serde_json::Value::pointer` reads it.
    pub(crate) fn pointer(&self, pointer: &str) -> Option<&Self> {
        if pointer.is_empty() {
            return Some(self);
        }
        let rest = pointer.strip_prefix('/')?;
        let mut at = self;
        for token in rest.split('/') {
            let token = token.replace("~1", "/").replace("~0", "~");
            at = match at {
                Self::Object(map) => map.get(&token)?,
                Self::Array(items) => items.get(parse_index(&token)?)?,
                _ => return None,
            };
        }
        Some(at)
    }

    /// [`Value::pointer`], mutable.
    pub(crate) fn pointer_mut(&mut self, pointer: &str) -> Option<&mut Self> {
        if pointer.is_empty() {
            return Some(self);
        }
        let rest = pointer.strip_prefix('/')?;
        let mut at = self;
        for token in rest.split('/') {
            let token = token.replace("~1", "/").replace("~0", "~");
            at = match at {
                Self::Object(map) => map.get_mut(&token)?,
                Self::Array(items) => items.get_mut(parse_index(&token)?)?,
                _ => return None,
            };
        }
        Some(at)
    }

    /// The `serde_json` value this value holds.
    pub(crate) fn to_json(&self) -> serde_json::Value {
        match self {
            Self::Null => serde_json::Value::Null,
            Self::Bool(b) => serde_json::Value::Bool(*b),
            Self::Number(n) => serde_json::Value::Number(n.clone()),
            Self::String(s) => serde_json::Value::String(s.to_string()),
            Self::Array(items) => {
                serde_json::Value::Array(items.iter().map(Self::to_json).collect())
            }
            Self::Object(map) => serde_json::Value::Object(
                map.iter()
                    .map(|(k, v)| (k.as_str().to_string(), v.to_json()))
                    .collect(),
            ),
        }
    }

    /// [`Value::to_json`], consuming the value.
    pub(crate) fn into_json(self) -> serde_json::Value {
        match self {
            Self::Null => serde_json::Value::Null,
            Self::Bool(b) => serde_json::Value::Bool(b),
            Self::Number(n) => serde_json::Value::Number(n),
            Self::String(s) => serde_json::Value::String(s.into_owned()),
            Self::Array(items) => {
                serde_json::Value::Array(items.into_iter().map(Self::into_json).collect())
            }
            Self::Object(map) => {
                // Sorted and unique already: inserts skip the sort and buffer of a collect.
                let mut out = serde_json::Map::new();
                for (k, v) in map {
                    out.insert(k.0.into_owned(), v.into_json());
                }
                serde_json::Value::Object(out)
            }
        }
    }
}

fn parse_index(token: &str) -> Option<usize> {
    if token.starts_with('+') || (token.starts_with('0') && token.len() != 1) {
        return None;
    }
    token.parse().ok()
}

impl std::ops::Index<&str> for Value {
    type Output = Self;

    fn index(&self, key: &str) -> &Self {
        self.get(key).unwrap_or(&NULL)
    }
}

impl std::ops::Index<usize> for Value {
    type Output = Self;

    fn index(&self, at: usize) -> &Self {
        self.get(at).unwrap_or(&NULL)
    }
}

impl From<serde_json::Value> for Value {
    fn from(value: serde_json::Value) -> Self {
        match value {
            serde_json::Value::Null => Self::Null,
            serde_json::Value::Bool(b) => Self::Bool(b),
            serde_json::Value::Number(n) => Self::Number(n),
            serde_json::Value::String(s) => Self::String(Cow::Owned(s)),
            serde_json::Value::Array(items) => {
                Self::Array(items.into_iter().map(Self::from).collect())
            }
            serde_json::Value::Object(map) => {
                let mut entries: Vec<(Key, Self)> = map
                    .into_iter()
                    .map(|(k, v)| (Key::from(k), Self::from(v)))
                    .collect();
                // Sorted already unless a dependency turns on `preserve_order`.
                entries.sort_by(|(a, _), (b, _)| a.as_str().cmp(b.as_str()));
                Self::Object(Map(entries))
            }
        }
    }
}

/// `s`, borrowed from the schema where it is a node type name.
fn text(s: &str) -> Cow<'static, str> {
    crate::ast::owned::Node::tag_index(s)
        .and_then(|at| crate::ast::owned::NODE_TYPES.get(usize::from(at)))
        .map_or_else(|| Cow::Owned(s.to_owned()), |name| Cow::Borrowed(*name))
}

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Self::String(text(s))
    }
}

impl From<&String> for Value {
    fn from(s: &String) -> Self {
        Self::String(text(s))
    }
}

impl From<String> for Value {
    fn from(s: String) -> Self {
        Self::String(Cow::Owned(s))
    }
}

impl From<Cow<'_, str>> for Value {
    fn from(s: Cow<'_, str>) -> Self {
        match s {
            Cow::Borrowed(s) => Self::String(text(s)),
            Cow::Owned(s) => Self::String(Cow::Owned(s)),
        }
    }
}

impl From<bool> for Value {
    fn from(b: bool) -> Self {
        Self::Bool(b)
    }
}

macro_rules! from_number {
    ($($t:ty),*) => {$(
        impl From<$t> for Value {
            fn from(n: $t) -> Self {
                Self::Number(serde_json::Number::from(n))
            }
        }
    )*};
}
from_number!(u8, u16, u32, u64, usize, i8, i16, i32, i64, isize);

impl From<f64> for Value {
    fn from(n: f64) -> Self {
        serde_json::Number::from_f64(n).map_or(Self::Null, Self::Number)
    }
}

impl<T: Into<Self>> From<Vec<T>> for Value {
    fn from(items: Vec<T>) -> Self {
        Self::Array(items.into_iter().map(Into::into).collect())
    }
}

impl From<&Self> for Value {
    fn from(value: &Self) -> Self {
        value.clone()
    }
}

impl From<&[Self]> for Value {
    fn from(items: &[Self]) -> Self {
        Self::Array(items.to_vec())
    }
}

impl From<Map> for Value {
    fn from(map: Map) -> Self {
        Self::Object(map)
    }
}

impl<T: Into<Self>> From<Option<T>> for Value {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Null, Into::into)
    }
}

impl PartialEq<str> for Value {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == Some(other)
    }
}

impl PartialEq<&str> for Value {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == Some(*other)
    }
}

impl PartialEq<String> for Value {
    fn eq(&self, other: &String) -> bool {
        self.as_str() == Some(other.as_str())
    }
}

impl PartialEq<bool> for Value {
    fn eq(&self, other: &bool) -> bool {
        self.as_bool() == Some(*other)
    }
}

impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.to_json().fmt(f)
    }
}

/// An import object: `obj! { "type" => "text", "value" => s }`.
macro_rules! obj {
    ($($key:literal => $value:expr),* $(,)?) => {{
        let mut map = $crate::shared_value::Map::with_capacity(<[&str]>::len(&[$($key),*]));
        $( map.insert($crate::shared_value::Key::from($key), $crate::shared_value::Value::from($value)); )*
        $crate::shared_value::Value::Object(map)
    }};
}
pub(crate) use obj;

/// An import array: `arr![a, b]`.
macro_rules! arr {
    ($($item:expr),* $(,)?) => {
        $crate::shared_value::Value::Array(vec![$($crate::shared_value::Value::from($item)),*])
    };
}
pub(crate) use arr;

#[cfg(test)]
mod tests {
    use super::{Key, Map, Value};

    #[test]
    fn known_keys_are_sorted() {
        assert!(super::KNOWN.is_sorted());
        assert!(matches!(Key::of("type").0, std::borrow::Cow::Borrowed(_)));
        assert!(matches!(Key::of("other").0, std::borrow::Cow::Owned(_)));
    }

    #[test]
    fn converts_to_the_serde_json_value_in_key_order() {
        let json = serde_json::json!({"type": "x", "b": [1, -2, 1.5, null, true, "s"], "a": {"z": 1, "Z": 2, "é": 3, "": 4}});
        let value = Value::from(json.clone());
        assert_eq!(value.to_json(), json);
        assert_eq!(value.to_json().to_string(), json.to_string());
        let mut map = Map::new();
        for k in ["type", "children", "a", "Z", "é", ""] {
            map.insert(Key::of(k), Value::from(k));
        }
        let built = Value::Object(map).to_json();
        let mut expected = serde_json::Map::new();
        for k in ["type", "children", "a", "Z", "é", ""] {
            expected.insert(k.to_string(), k.into());
        }
        assert_eq!(
            built.to_string(),
            serde_json::Value::Object(expected).to_string()
        );
        assert_eq!(value.pointer("/a/z"), Some(&Value::from(1)));
        assert_eq!(value.pointer("/b/1").and_then(Value::as_i64), Some(-2));
    }
}
