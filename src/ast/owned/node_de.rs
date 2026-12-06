//! `Node` decoding without serde's internally tagged buffer (carve-rs#5520).
//!
//! The derive buffers every node's whole map before it reads the tag. Here a
//! leading `type` key picks the variant and the remaining fields stream into
//! it; any other order buffers that one map into the compact value, whose
//! deserializer yields `type` first, so nested nodes stream again.

use super::generated::{NODE_TYPES, Node};
use crate::shared_value::{Key, KeySeed, Value};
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
fn buffered<'de, A: MapAccess<'de>>(key: Key, mut map: A) -> Result<Node, A::Error> {
    let mut rest = crate::shared_value::Map::with_capacity(map.size_hint().map_or(1, |n| n + 1));
    rest.insert(key, map.next_value::<Value>()?);
    while let Some(key) = map.next_key_seed(KeySeed)? {
        if rest.insert(key, map.next_value()?).is_some() {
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
    Other(Key),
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
        Ok(if v == "type" { First::Type } else { First::Other(Key::of(v)) })
    }

    fn visit_string<E: de::Error>(self, v: String) -> Result<First, E> {
        Ok(if v == "type" {
            First::Type
        } else {
            First::Other(KeySeed.visit_string(v)?)
        })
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
        f.write_str("variant identifier")
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<u16, E> {
        Node::tag_index(v).ok_or_else(|| E::unknown_variant(v, NODE_TYPES))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use crate::ast::owned::Document;
    use crate::shared_value::{Value, decode_document};

    fn trees() -> Vec<(String, serde_json::Value)> {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/spec-trees");
        let mut out = Vec::new();
        for name in [
            "examples-html.json",
            "examples-includes.json",
            "examples-syntax-blocks.json",
            "examples-syntax-inline.json",
            "examples-writer.json",
            "metadata-blocks.json",
            "nodes.json",
            "positions.json",
            "refused.json",
        ] {
            let text = std::fs::read_to_string(format!("{dir}/{name}")).unwrap();
            let file: serde_json::Value = unbounded(&text).unwrap();
            for entry in file["trees"].as_array().unwrap() {
                let mut tree = entry["tree"].clone();
                if let Some(map) = tree.as_object_mut() {
                    map.remove("type");
                    out.push((format!("{name} {}", entry["id"]), tree));
                }
            }
        }
        out
    }

    fn unbounded<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, serde_json::Error> {
        let mut de = serde_json::Deserializer::from_str(text);
        de.disable_recursion_limit();
        T::deserialize(&mut de)
    }

    /// The JSON text of `v` with every object's keys in reverse order.
    fn reversed(v: &serde_json::Value, out: &mut String) {
        match v {
            serde_json::Value::Object(map) => {
                out.push('{');
                for (i, (k, v)) in map.iter().rev().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(&serde_json::to_string(k).unwrap());
                    out.push(':');
                    reversed(v, out);
                }
                out.push('}');
            }
            serde_json::Value::Array(items) => {
                out.push('[');
                for (i, v) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    reversed(v, out);
                }
                out.push(']');
            }
            other => out.push_str(&other.to_string()),
        }
    }

    fn decoded(r: Result<Document, impl std::fmt::Display>) -> Result<Document, String> {
        r.map_err(|e| e.to_string())
    }

    #[test]
    fn every_key_order_and_source_decodes_the_same_tree() {
        // The fixture trees nest deeper than the default test stack allows.
        std::thread::Builder::new()
            .stack_size(256 << 20)
            .spawn(same_tree_from_every_route)
            .unwrap()
            .join()
            .unwrap();
    }

    fn same_tree_from_every_route() {
        let trees = trees();
        assert!(trees.len() > 700, "{}", trees.len());
        let mut ok = 0;
        for (id, tree) in &trees {
            let sorted = decoded(serde_json::from_value::<Document>(tree.clone()));
            let text = decoded(unbounded::<Document>(&tree.to_string()));
            let mut rev = String::new();
            reversed(tree, &mut rev);
            let rev = decoded(unbounded::<Document>(&rev));
            let compact = decoded(decode_document(Value::from(tree.clone())));
            for (route, other) in [("text", &text), ("reversed", &rev), ("compact", &compact)] {
                assert_eq!(sorted.is_ok(), other.is_ok(), "{id} {route}: {sorted:?} vs {other:?}");
                if let (Ok(a), Ok(b)) = (&sorted, other) {
                    assert_eq!(a, b, "{id} {route}");
                }
            }
            if let Ok(doc) = sorted {
                let back = serde_json::to_value(&doc).unwrap();
                assert_eq!(decoded(serde_json::from_value::<Document>(back)), Ok(doc), "{id}");
                ok += 1;
            }
        }
        assert!(ok > 700, "{ok}");
    }

    fn node_error(json: &str) -> String {
        serde_json::from_str::<crate::ast::owned::Node>(json).unwrap_err().to_string()
    }

    #[test]
    fn a_node_without_a_known_tag_is_refused() {
        assert!(node_error(r#"{"value":"x"}"#).contains("missing field `type`"));
        assert!(node_error("{}").contains("missing field `type`"));
        assert!(node_error(r#"{"type":"nope","value":"x"}"#).contains("unknown variant `nope`"));
        assert!(node_error(r#"{"value":"x","type":"nope"}"#).contains("unknown variant `nope`"));
        assert!(node_error(r#"{"type":1}"#).contains("invalid type"));
        assert!(node_error(r#""text""#).contains("invalid type"));
        assert!(node_error(r#"{"type":"text","value":"x","extra":1}"#).contains("unknown field `extra`"));
        assert!(node_error(r#"{"value":"x","extra":1,"type":"text"}"#).contains("unknown field `extra`"));
        assert!(node_error(r#"{"type":"text","type":"text","value":"x"}"#).contains("type"));
    }

    #[test]
    fn a_node_reads_the_same_with_its_tag_anywhere() {
        let first: crate::ast::owned::Node =
            serde_json::from_str(r#"{"type":"text","value":"x"}"#).unwrap();
        let last: crate::ast::owned::Node =
            serde_json::from_str(r#"{"value":"x","type":"text"}"#).unwrap();
        assert_eq!(first, last);
        assert_eq!(first.type_name(), "text");
    }
}
