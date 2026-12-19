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

/// The lengths of a node's child lists in schema order. The owned slot
/// visitor follows the same order, including empty ruby and extension slots.
#[derive(Default)]
struct Lists(smallvec::SmallVec<[usize; 1]>);

impl Lists {
    /// Metadata and citation locators are opaque to the list visitor.
    fn paths(kind: &str) -> Option<impl Iterator<Item = &'static str> + use<>> {
        let rows = crate::api::render_view::slot_rows().get("nodes")?;
        let paths = rows.get(kind)?.as_array()?;
        Some(
            paths
                .iter()
                .filter_map(|path| path.as_str())
                .filter(|path| !path.contains('.') || path.ends_with(".*")),
        )
    }

    fn restore(self, node: &mut owned::Node, children: owned::Children) -> Option<()> {
        let mut lengths = self.0.into_iter();
        let mut children = children.into_iter();
        let mut complete = true;
        node.for_each_slot_mut(&mut |slot| {
            if let owned::SlotMut::List(list) = slot {
                if let Some(len) = lengths.next() {
                    *list = children.by_ref().take(len).collect();
                    complete &= list.len() == len;
                } else {
                    complete = false;
                }
            }
        });
        (complete && lengths.next().is_none() && children.next().is_none()).then_some(())
    }
}

/// Decode one shallow node at a time. A recursive deserializer can exhaust
/// the thread stack even within the legal opener count of one definition.
pub(super) fn decode(value: Value) -> Option<owned::Node> {
    let mut pending = vec![value].into_iter();
    let mut parents = Vec::new();
    let mut done = owned::Children::new();
    loop {
        if let Some(mut item) = pending.next() {
            let paths = Lists::paths(item.get("type").and_then(|kind| kind.as_str())?)?;
            let mut lists = Lists::default();
            let mut children = Vec::new();
            let mut detach = |list: &mut Vec<_>| {
                lists.0.push(list.len());
                if children.is_empty() {
                    children = std::mem::take(list);
                } else {
                    children.append(list);
                }
            };
            for path in paths {
                if let Some(root) = path.strip_suffix(".*") {
                    if let Some(slots) = item.get_mut(root).and_then(|v| v.as_object_mut()) {
                        for slot in slots.values_mut() {
                            detach(slot.as_array_mut()?);
                        }
                    }
                } else if let Some(list) = item.get_mut(path).and_then(Value::as_array_mut) {
                    detach(list);
                }
            }
            let node: owned::Node = owned::from_value(item).ok()?;
            if children.is_empty() {
                done.push(node);
            } else {
                parents.push((pending, done, node, lists));
                pending = children.into_iter();
                done = owned::Children::new();
            }
        } else if let Some((rest, mut siblings, mut node, lists)) = parents.pop() {
            lists.restore(&mut node, done)?;
            siblings.push(node);
            pending = rest;
            done = siblings;
        } else {
            return done.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{decode, owned};
    use owned::{Node, Ruby, RubyPair, Span, Text};

    #[test]
    fn ruby_lists_keep_their_order_across_empty_slots() -> Result<(), serde_json::Error> {
        let text = |value: &str| {
            Node::Text(Box::new(Text {
                value: value.into(),
                ..Default::default()
            }))
        };
        let mut annotation = text("reading");
        for _ in 0..150 {
            annotation = Node::Span(Box::new(Span {
                children: vec![annotation].into(),
                ..Default::default()
            }));
        }
        let first = Node::RubyPair(Box::new(RubyPair {
            base: vec![text("first")].into(),
            ..Default::default()
        }));
        let second = Node::RubyPair(Box::new(RubyPair {
            base: vec![text("second")].into(),
            annotation: vec![annotation].into(),
            ..Default::default()
        }));
        let ruby = Node::Ruby(Box::new(Ruby {
            pairs: vec![first, second].into(),
            ..Default::default()
        }));
        assert_eq!(decode(owned::to_value(&ruby)?), Some(ruby));
        Ok(())
    }
}
