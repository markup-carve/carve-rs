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

pub(super) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Node, D::Error> {
    deserializer.deserialize_map(NodeVisitor)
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
    rest.insert_repeat(key, map.next_value::<Value>()?);
    let mut tags = 0;
    while let Some(key) = map.next_key_seed(KeySeed)? {
        tags += usize::from(key.as_str() == "type");
        rest.insert_repeat(key, map.next_value()?);
    }
    match tags {
        0 => return Err(de::Error::missing_field("type")),
        1 => {}
        _ => return Err(de::Error::duplicate_field("type")),
    }
    deserialize(Value::Object(rest)).map_err(de::Error::custom)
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
#[allow(clippy::unwrap_used)]
mod tests {
    use crate::ast::owned::wire::De;
    use crate::ast::owned::{Document, Node, document_from_value, from_value, to_value};
    use crate::shared_value::{Value, decode_document};

    fn node(json: &str) -> Result<Node, String> {
        serde_json::from_str::<De<Node>>(json).map(|d| d.0).map_err(|e| e.to_string())
    }

    const TREE: &str = r#"{"astVersion":"3.0","children":[
        {"type":"paragraph","attrs":{"id":"p"},"children":[
            {"type":"emphasis","children":[{"type":"text","value":"a"}]},
            {"children":[{"value":"b","type":"text"}],"type":"strong"}
        ]},
        {"type":"block_quote","children":[
            {"children":[{"type":"text","value":"c"}],"type":"paragraph"}
        ]}
    ]}"#;

    #[test]
    fn every_route_decodes_the_same_tree() {
        let De(text): De<Document> = serde_json::from_str(TREE).unwrap();
        let buffered: Value = serde_json::from_str(TREE).unwrap();
        assert_eq!(decode_document(buffered).unwrap(), text);
        let sorted = to_value(&text).unwrap();
        assert_eq!(from_value::<Document>(sorted.clone()).unwrap(), text);
        assert_eq!(decode_document(Value::from(sorted)).unwrap(), text);
    }

    #[test]
    fn node_lists_read_apart_keep_their_place() {
        let list = |name: &str| format!(r#"[{{"type":"text","value":"{name} 1"}},{{"type":"strong","children":[{{"type":"text","value":"{name} 2"}}]}}]"#);
        let inline = format!(
            r#"{{"type":"inline_extension","name":"ex.a","version":"1","children":{},"fallback":{},"slots":{{"b":{},"a":[],"c":{}}}}}"#,
            list("children"), list("fallback"), list("b"), list("c")
        );
        let block = format!(
            r#"{{"type":"block_extension","name":"ex.b","version":"1","children":[],"fallback":[{{"type":"paragraph","children":{}}}],"slots":{{"x":[{{"type":"include","path":"p","children":[]}},{{"type":"paragraph","children":[{inline}]}}]}}}}"#,
            list("inner")
        );
        let json = format!(r#"{{"astVersion":"3.0","children":[{block},{block}]}}"#);
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        let whole = from_value::<Document>(value.clone());
        assert_eq!(document_from_value(value).unwrap(), whole.unwrap());
    }

    #[test]
    fn a_node_reads_the_same_with_its_tag_anywhere() {
        let first = node(r#"{"type":"text","value":"x"}"#).unwrap();
        assert_eq!(node(r#"{"value":"x","type":"text"}"#).unwrap(), first);
        assert_eq!(first.type_name(), "text");
    }

    #[test]
    fn a_node_without_a_known_tag_is_refused() {
        let refused = [
            (r#"{"value":"x"}"#, "missing field `type`"),
            ("{}", "missing field `type`"),
            (r#"{"type":"nope","value":"x"}"#, "unknown variant `nope`"),
            (r#"{"value":"x","type":"nope"}"#, "unknown variant `nope`"),
            (r#"{"type":1}"#, "expected variant identifier"),
            (r#""text""#, "invalid type"),
            (r#"{"type":"text","value":"x","extra":1}"#, "unknown field `extra`"),
            (r#"{"value":"x","extra":1,"type":"text"}"#, "unknown field `extra`"),
            (r#"{"value":"x","type":"text","type":"text"}"#, "duplicate field `type`"),
        ];
        for (json, message) in refused {
            let error = node(json).unwrap_err();
            assert!(error.contains(message), "{json}: {error}");
        }
    }

    #[test]
    fn a_repeated_field_is_refused_in_either_key_order() {
        for json in [
            r#"{"type":"text","value":"x","value":"y"}"#,
            r#"{"value":"x","value":"y","type":"text"}"#,
            r#"{"type":"span","attrs":{"id":"a","id":"b"},"children":[]}"#,
            r#"{"attrs":{"id":"a","id":"b"},"children":[],"type":"span"}"#,
        ] {
            assert!(node(json).unwrap_err().contains("duplicate field"), "{json}");
        }
    }
}
