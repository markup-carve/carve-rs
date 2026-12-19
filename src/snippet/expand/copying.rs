//! Copy filtering and derived-text accounting (C2-N-092, C2-N-094).

use super::{Map, NODE_COST, Value, owned};

fn opaque_bytes(v: &Value, keys: bool) -> usize {
    match v {
        Value::String(s) => s.len(),
        Value::Array(a) => a.iter().map(|x| opaque_bytes(x, keys)).sum(),
        Value::Object(m) => m
            .iter()
            .map(|(k, x)| if keys { k.len() } else { 0 } + opaque_bytes(x, keys))
            .sum(),
        _ => 0,
    }
}

pub(super) fn is_node(v: &Value) -> bool {
    v.as_object().is_some_and(|m| m.contains_key("type"))
}

/// A copy of tree JSON with its node count and the bytes of its strings (C2-N-094).
#[derive(Default)]
pub(super) struct Copy {
    pub(super) count: usize,
    pub(super) bytes: usize,
}

fn dropped(node: &Map<String, Value>, field: &str) -> bool {
    if field == "pos" || field == "segments" {
        return true;
    }
    let Some(name) = node.get("type").and_then(Value::as_str) else {
        return false;
    };
    let Some((_, fields)) = crate::tables::NODE_RESULTS.iter().find(|(n, _)| *n == name) else {
        return false;
    };
    let Some((_, when)) = fields.iter().find(|(f, _)| *f == field) else {
        return false;
    };
    match *when {
        Some("reference use") => node.contains_key("key"),
        Some("derived from authored span mark") => node.contains_key("span"),
        _ => true,
    }
}

impl Copy {
    /// C2-N-092: the copy of one node, without positions, authored ids,
    /// annotation ids and resolution fields. A use keeps its position, which the
    /// pass reads and drops (the finding of a refused copied use names the use the copy came from).
    pub(super) fn node(&mut self, v: &Value) -> Value {
        let Some(m) = v.as_object() else {
            return v.clone();
        };
        self.count += 1;
        let keep_pos = m.get("type").and_then(Value::as_str) == Some("snippet_use");
        let mut out = Map::new();
        for (field, value) in m {
            if (field == "pos" && keep_pos) || !dropped(m, field) {
                if field == "pos" {
                    out.insert(field.clone(), value.clone());
                } else if let Some(c) = self.field(field, value) {
                    out.insert(field.clone(), c);
                }
            }
        }
        Value::Object(out)
    }

    fn field(&mut self, field: &str, value: &Value) -> Option<Value> {
        match field {
            "attrs" => self.attrs(value),
            "data" => self.data(value),
            "metadata" => Some(self.metadata(value)),
            "slots" if value.is_object() => Some(Value::Object(
                value
                    .as_object()?
                    .iter()
                    .map(|(k, v)| (k.clone(), self.list_or(v)))
                    .collect(),
            )),
            "props" | "payload" => {
                self.bytes += opaque_bytes(value, true);
                Some(value.clone())
            }
            _ => Some(self.plain(value)),
        }
    }

    /// The attributes without the authored id; their classes and pairs are counted.
    fn attrs(&mut self, value: &Value) -> Option<Value> {
        let mut a = value.as_object()?.clone();
        a.remove("id");
        if a.is_empty() {
            return None;
        }
        self.bytes += a.get("classes").map_or(0, |c| opaque_bytes(c, false));
        self.bytes += a
            .get("keyValues")
            .and_then(Value::as_array)
            .map_or(0, |pairs| {
                pairs.iter().map(|p| opaque_bytes(p, false)).sum()
            });
        Some(Value::Object(a))
    }

    /// The data without annotation ids; its keys and strings are counted.
    fn data(&mut self, value: &Value) -> Option<Value> {
        let mut d = value.as_object()?.clone();
        if let Some(Value::Object(note)) = d.get_mut("carve.annotation") {
            note.remove("ids");
            if note.is_empty() {
                d.remove("carve.annotation");
            }
        }
        if d.is_empty() {
            return None;
        }
        let d = Value::Object(d);
        self.bytes += opaque_bytes(&d, true);
        Some(d)
    }

    /// A field that is a node, a list of nodes, or a value whose strings are counted.
    fn plain(&mut self, value: &Value) -> Value {
        match value {
            Value::Array(a) if !a.is_empty() && a.iter().all(is_node) => {
                Value::Array(a.iter().map(|x| self.node(x)).collect())
            }
            v if is_node(v) => self.node(v),
            v => {
                self.bytes += opaque_bytes(v, false);
                v.clone()
            }
        }
    }

    fn list_or(&mut self, v: &Value) -> Value {
        match v {
            Value::Array(a) => Value::Array(a.iter().map(|x| self.node(x)).collect()),
            v => self.node(v),
        }
    }

    /// C2-N-094: metadata is opaque, its keys counted, except that a node it holds is a node of the copy.
    fn metadata(&mut self, v: &Value) -> Value {
        if is_node(v) {
            return self.node(v);
        }
        match v {
            Value::Array(a) => Value::Array(a.iter().map(|x| self.metadata(x)).collect()),
            Value::String(s) => {
                self.bytes += s.len();
                v.clone()
            }
            Value::Object(m) => Value::Object(
                m.iter()
                    .map(|(k, x)| {
                        self.bytes += k.len();
                        (k.clone(), self.metadata(x))
                    })
                    .collect(),
            ),
            _ => v.clone(),
        }
    }
}

/// C2-N-094: what a copy of `node` costs.
pub(crate) fn copy_cost(node: &Value) -> usize {
    let mut copy = Copy::default();
    copy.node(node);
    NODE_COST * copy.count + copy.bytes
}

/// Decode each wrapper separately. Serde's internally tagged node visitor
/// otherwise keeps a full deserializer stack per opener, even within a single
/// legal definition. The child list is restored in source order on exit.
pub(super) fn decode(value: Value) -> Option<owned::Node> {
    let mut pending = vec![value].into_iter();
    let mut parents = Vec::new();
    let mut done = owned::Children::new();
    loop {
        if let Some(mut item) = pending.next() {
            let children = item
                .get_mut("children")
                .and_then(Value::as_array_mut)
                .map(std::mem::take)
                .unwrap_or_default();
            let node: owned::Node = owned::from_value(item).ok()?;
            if children.is_empty() {
                done.push(node);
            } else {
                parents.push((pending, done, node));
                pending = children.into_iter();
                done = owned::Children::new();
            }
        } else if let Some((rest, mut siblings, mut node)) = parents.pop() {
            *node.children_mut()? = done;
            siblings.push(node);
            pending = rest;
            done = siblings;
        } else {
            return done.pop();
        }
    }
}
