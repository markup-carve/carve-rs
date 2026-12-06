//! `Node` decoding without serde's internally tagged buffer (carve-rs#5520).
//!
//! The derive buffers every node's whole map before it reads the tag. Here a
//! leading `type` key picks the variant and the remaining fields stream into
//! it; any other order buffers that one map into the compact value, whose
//! deserializer yields `type` first, so nested nodes stream again.

use super::generated::{NODE_TYPES, Node};
use crate::shared_value::Value;
use serde::de::{self, DeserializeSeed, Deserializer, MapAccess, Visitor};
use std::fmt;

impl<'de> serde::Deserialize<'de> for Node {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(NodeVisitor)
    }
}

struct NodeVisitor;

impl<'de> Visitor<'de> for NodeVisitor {
    type Value = Node;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("internally tagged enum Node")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Node, A::Error> {
        match map.next_key_seed(FirstKey)? {
            None => Err(de::Error::missing_field("type")),
            Some(First::Type) => {
                let index = map.next_value_seed(Tag)?;
                Node::from_tagged_map(index, map)
            }
            Some(First::Other(key)) => buffered(key, map),
        }
    }
}

/// Decodes a node whose `type` is not its first key from one buffered map.
fn buffered<'de, A: MapAccess<'de>>(key: String, mut map: A) -> Result<Node, A::Error> {
    let mut rest = crate::shared_value::Map::new();
    rest.insert(key.into(), map.next_value::<Value>()?);
    while let Some((key, value)) = map.next_entry::<String, Value>()? {
        if rest.insert(key.into(), value).is_some() {
            return Err(de::Error::custom("duplicate key in node"));
        }
    }
    if rest.get("type").is_none() {
        return Err(de::Error::missing_field("type"));
    }
    serde::Deserialize::deserialize(Value::Object(rest)).map_err(de::Error::custom)
}

enum First {
    Type,
    Other(String),
}

struct FirstKey;

impl<'de> DeserializeSeed<'de> for FirstKey {
    type Value = First;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<First, D::Error> {
        deserializer.deserialize_identifier(self)
    }
}

impl Visitor<'_> for FirstKey {
    type Value = First;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a node field name")
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<First, E> {
        Ok(if v == "type" { First::Type } else { First::Other(v.to_owned()) })
    }

    fn visit_string<E: de::Error>(self, v: String) -> Result<First, E> {
        Ok(if v == "type" { First::Type } else { First::Other(v) })
    }
}

struct Tag;

impl<'de> DeserializeSeed<'de> for Tag {
    type Value = u16;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<u16, D::Error> {
        deserializer.deserialize_identifier(self)
    }
}

impl Visitor<'_> for Tag {
    type Value = u16;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a node type name")
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<u16, E> {
        Node::tag_index(v).ok_or_else(|| E::unknown_variant(v, NODE_TYPES))
    }
}
