//! Small value helpers shared by ProseMirror rendering paths.

use super::kit::{self, array, carve_attr, clean, fields, str_of, typed};
use super::{Declared, Placement};
use serde_json::{Map, Value};

type Node = Map<String, Value>;

/// The objects of a JSON array; PHP's `is_array` list check.
pub(super) fn list(value: Option<&Value>) -> Vec<Node> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| v.as_object().cloned().unwrap_or_default())
            .collect(),
        _ => Vec::new(),
    }
}

pub(super) fn attrs1(key: &str, value: Value) -> Value {
    let mut m = Map::new();
    m.insert(key.into(), value);
    Value::Object(m)
}

pub(super) fn put(attrs: &mut Value, key: &str, value: Value) {
    if let Value::Object(m) = attrs {
        m.insert(key.into(), value);
    }
}

pub(super) fn block_atom(node: &Node) -> Node {
    let mut pm = typed("carveBlock");
    pm.insert(
        "attrs".into(),
        attrs1("carve", clean(&Value::Object(node.clone()))),
    );
    pm
}

pub(super) fn inline_atom(node: &Node, marks: &[Node]) -> Node {
    let mut pm = typed("carveInline");
    pm.insert(
        "attrs".into(),
        attrs1("carve", clean(&Value::Object(node.clone()))),
    );
    with_marks(pm, marks)
}

pub(super) fn with_marks(mut pm: Node, marks: &[Node]) -> Node {
    if !marks.is_empty() {
        pm.insert("marks".into(), array(super::marks::unique(marks)));
    }
    pm
}

pub(super) fn code_like(node: &Node, name: &str) -> Node {
    let value = str_of(node.get("value"));
    let mut carve = fields(node, &["value"]);
    // What saving would change on an edited block stays as it is on a loaded one.
    if name != "carveComment" && !value.is_empty() && !value.ends_with('\n') {
        carve.insert("$newline".into(), Value::Bool(false));
    }
    let loose = match carve.get("form").and_then(Value::as_str) {
        Some("line") => value.contains('\n') || value.ends_with([' ', '\t']),
        Some("braced") => value.contains('\n'),
        _ => false,
    };
    if loose {
        carve.insert("$loose".into(), Value::Bool(true));
    }
    let mut pm = typed(name);
    pm.insert("attrs".into(), attrs1("carve", carve_attr(carve)));
    if !value.is_empty() {
        let mut text = typed("text");
        text.insert("text".into(), Value::String(value));
        pm.insert("content".into(), array(vec![text]));
    }
    pm
}

pub(super) fn code_block(node: &Node) -> Node {
    let value = str_of(node.get("value"));
    let newline = value.ends_with('\n');
    let text = if newline && !value.ends_with("\n\n") {
        value.get(..value.len() - 1).unwrap_or_default().to_string()
    } else {
        value
    };
    let mut carve = fields(node, &["value", "syntax"]);
    if !newline {
        carve.insert("$newline".into(), Value::Bool(false));
    }
    let mut attrs = Map::new();
    attrs.insert(
        "language".into(),
        node.get("syntax").cloned().unwrap_or(Value::Null),
    );
    attrs.insert("carve".into(), carve_attr(carve));
    let mut pm = typed("codeBlock");
    pm.insert("attrs".into(), Value::Object(attrs));
    if !text.is_empty() {
        let mut t = typed("text");
        t.insert("text".into(), Value::String(text));
        pm.insert("content".into(), array(vec![t]));
    }
    pm
}

pub(super) fn task_checked(task: Option<&Value>) -> bool {
    matches!(
        task.and_then(|t| t.get("mark")).and_then(Value::as_str),
        Some("x" | "X")
    )
}

/// Whether the table has counts and no mark cells: an imported span
/// (C2-A-093), which saves back without marks.
pub(super) fn bare_spans(node: &Node) -> bool {
    let mut counted = false;
    for section in list(node.get("children")) {
        for row in list(section.get("children")) {
            for cell in list(row.get("children")) {
                if cell.contains_key("span") {
                    return false;
                }
                let above_one = |key: &str| {
                    cell.get(key)
                        .filter(|v| !v.is_null())
                        .and_then(Value::as_f64)
                        .is_some_and(|n| n > 1.0)
                };
                counted = counted || above_one("colspan") || above_one("rowspan");
            }
        }
    }
    counted
}

/// Whether `node` is exactly what a declared entry saves, so loading it as
/// the host type loses nothing.
pub(super) fn declared(entry: &Declared, node: &Node, position: Placement, atom: bool) -> bool {
    let Declared {
        class, attributes, ..
    } = entry;
    if entry.position != position
        || node.get("type").and_then(Value::as_str) != Some(position.tree_type())
        || !fields(node, &["children", "attrs"]).is_empty()
    {
        return false;
    }
    if atom && !kit::nodes(node.get("children")).is_empty() {
        return false;
    }
    let attrs = kit::map(node.get("attrs"));
    if attrs.keys().any(|k| k != "classes" && k != "keyValues")
        || attrs.get("classes") != Some(&Value::Array(vec![Value::String(class.clone())]))
    {
        return false;
    }
    declared_pairs(attributes, attrs.get("keyValues"))
}

/// Whether `pairs` are key/value pairs of distinct keys the entry declares.
pub(super) fn declared_pairs(attributes: &[String], pairs: Option<&Value>) -> bool {
    let pairs = match pairs {
        None | Some(Value::Null) => return true,
        Some(Value::Array(pairs)) => pairs,
        Some(_) => return false,
    };
    let mut seen: Vec<&str> = Vec::new();
    for pair in pairs {
        let Some(key) = pair.get(0).and_then(Value::as_str) else {
            return false;
        };
        if !pair.get(1).is_some_and(Value::is_string)
            || seen.contains(&key)
            || !attributes.iter().any(|a| a == key)
        {
            return false;
        }
        seen.push(key);
    }
    true
}

/// The ProseMirror attributes of a declared node: its key/value pairs.
pub(super) fn declared_attrs(node: &Node) -> Map<String, Value> {
    let mut out = Map::new();
    let attrs = kit::map(node.get("attrs"));
    if let Some(Value::Array(pairs)) = attrs.get("keyValues") {
        for pair in pairs {
            if let (Some(k), Some(v)) = (
                pair.get(0).and_then(Value::as_str),
                pair.get(1).and_then(Value::as_str),
            ) {
                out.insert(k.into(), Value::String(v.into()));
            }
        }
    }
    out
}
