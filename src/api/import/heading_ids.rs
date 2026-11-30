//! carve#7116: the published heading ids of a Markdown or GFM import, kept as
//! authored ids (C2-H-022, C2-H-024), as the 0.1 `preserveHeadingIds` route did.

use crate::api::{Error, Options, Tree};
use serde_json::{Map, Value};

/// Refuses a list with an empty id or one holding whitespace.
pub(super) fn check(ids: &[String]) -> Result<(), Error> {
    if ids
        .iter()
        .any(|id| id.is_empty() || id.chars().any(char::is_whitespace))
    {
        return Err(Error::option("preserveHeadingIds", "not a list of ids"));
    }
    Ok(())
}

/// Gives the heading at each position its published id unless the renderer
/// would write that id anyway. Headings count in tree order, a node's
/// `children` before its other slots, as the generated visitor walks them.
pub(super) fn apply(value: &mut Value, ids: &[String]) -> Result<(), Error> {
    let mut headings = Vec::new();
    collect(value, &mut headings);
    if headings.len() != ids.len() {
        return Err(Error::ImportInput {
            message: format!(
                "preserveHeadingIds gives {} ids for {} headings",
                ids.len(),
                headings.len()
            ),
        });
    }
    if ids.is_empty() {
        return Ok(());
    }
    let written = rendered_ids(value)?;
    let mut at = 0usize;
    visit_mut(value, &mut |heading| {
        if let (Some(id), Some(current)) = (ids.get(at), written.get(at))
            && current.as_deref() != Some(id.as_str())
        {
            set_id(heading, id);
        }
        at += 1;
    });
    Ok(())
}

/// The id each heading renders with today: its authored id, else the
/// generated one, in the order of [`collect`].
fn rendered_ids(value: &Value) -> Result<Vec<Option<String>>, Error> {
    let tree = Tree::trusted_imported(value.clone()).map_err(|e| Error::ImportInput {
        message: format!("the imported tree cannot be decoded: {e}"),
    })?;
    let arena = crate::Arena::new();
    let mut resolved = tree.document().in_arena(&arena);
    crate::resolve::resolve(&mut resolved, &Options::default(), &arena);
    let mut out = Vec::new();
    for node in &*resolved.children {
        heading_ids(node, &mut out);
    }
    Ok(out)
}

fn heading_ids(node: &crate::ast::Node<'_>, out: &mut Vec<Option<String>>) {
    if let crate::ast::Node::Heading(heading) = node {
        let id = heading
            .attrs
            .and_then(|attrs| attrs.id)
            .or(heading.generated_id);
        out.push(id.map(str::to_owned));
    }
    node.for_each_child(&mut |child| heading_ids(child, out));
}

fn collect<'v>(value: &'v Value, out: &mut Vec<&'v Map<String, Value>>) {
    let Value::Object(map) = value else {
        if let Value::Array(items) = value {
            for item in items {
                collect(item, out);
            }
        }
        return;
    };
    if map.get("type").and_then(Value::as_str) == Some("heading") {
        out.push(map);
    }
    for key in slot_order(map) {
        if let Some(child) = map.get(key) {
            collect(child, out);
        }
    }
}

fn visit_mut(value: &mut Value, f: &mut dyn FnMut(&mut Map<String, Value>)) {
    let Value::Object(map) = value else {
        if let Value::Array(items) = value {
            for item in items {
                visit_mut(item, f);
            }
        }
        return;
    };
    if map.get("type").and_then(Value::as_str) == Some("heading") {
        f(map);
    }
    let keys: Vec<String> = slot_order(map).map(str::to_owned).collect();
    for key in keys {
        if let Some(child) = map.get_mut(&key) {
            visit_mut(child, f);
        }
    }
}

/// `children` first, then the other node slots in key order.
fn slot_order(map: &Map<String, Value>) -> impl Iterator<Item = &str> {
    let children = map.contains_key("children").then_some("children");
    children.into_iter().chain(
        map.iter()
            .filter(|(key, v)| {
                !matches!(key.as_str(), "children" | "attrs" | "data")
                    && (v.is_object() || v.is_array())
            })
            .map(|(key, _)| key.as_str()),
    )
}

fn set_id(heading: &mut Map<String, Value>, id: &str) {
    let attrs = heading
        .entry("attrs")
        .or_insert_with(|| Value::Object(Map::new()));
    if let Value::Object(attrs) = attrs {
        attrs.insert("id".into(), Value::String(id.to_owned()));
    }
}
