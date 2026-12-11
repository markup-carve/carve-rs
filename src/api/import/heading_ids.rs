//! carve#7116: the published heading ids of a Markdown or GFM import, kept as
//! authored ids (C2-H-022, C2-H-024), as the 0.1 `preserveHeadingIds` route did.

use crate::api::{Error, ImportFormat, ImportInputReason, Tree};
use crate::import::value::{Map, Value};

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
pub(super) fn apply(value: &mut Value, ids: &[String], from: ImportFormat) -> Result<(), Error> {
    let mut headings = Vec::new();
    collect(value, &mut headings);
    if headings.len() != ids.len() {
        return Err(Error::import_input(
            from,
            ImportInputReason::InvalidInput,
            format!(
                "preserveHeadingIds gives {} ids for {} headings",
                ids.len(),
                headings.len()
            ),
        ));
    }
    if ids.is_empty() {
        return Ok(());
    }
    let generated = generated_ids(value, ids)?;
    let mut at = 0usize;
    visit_mut(value, &mut |heading| {
        // A heading the resolve does not number, such as one in an unused note, takes its published id as written.
        if let Some(id) = ids.get(at)
            && generated
                .get(at)
                .is_none_or(|g| g.as_deref() != Some(id.as_str()))
        {
            set_id(heading, id);
        }
        at += 1;
    });
    Ok(())
}

/// The generated id of each heading in the order of [`collect`], where the
/// source written with the published ids applied so far keeps it
/// (carve#7174). A heading that keeps another authored id gives it up
/// first, as the 0.1 route did.
fn generated_ids(value: &Value, ids: &[String]) -> Result<Vec<Option<String>>, Error> {
    let mut copy = value.clone();
    let mut at = 0usize;
    visit_mut(&mut copy, &mut |heading| {
        let authored = heading
            .get("attrs")
            .and_then(|a| a.get("id"))
            .and_then(Value::as_str);
        if let Some(id) = ids.get(at)
            && authored.is_some_and(|a| a != id)
        {
            set_id(heading, id);
        }
        at += 1;
    });
    let tree = Tree::trusted_imported_value(copy).map_err(|e| {
        Error::import_input(
            ImportFormat::Markdown,
            ImportInputReason::InvalidInput,
            format!("the imported tree cannot be decoded: {e}"),
        )
    })?;
    let arena = crate::Arena::new();
    let mut resolved = tree.document().in_arena(&arena);
    let mut headings = Vec::new();
    for node in &*resolved.children {
        heading_addrs(node, &mut headings);
    }
    let published = headings
        .iter()
        .zip(ids)
        .map(|(at, id)| (*at, id.clone()))
        .collect();
    crate::resolve::resolve_published_ids(&mut resolved, published, &arena);
    let mut out = Vec::new();
    for node in &*resolved.children {
        generated(node, &mut out);
    }
    Ok(out)
}

/// The generated id of each heading in the order of [`visit_mut`]; `None`
/// for a heading with an authored id or one the resolve does not number.
pub(in crate::api) fn native_generated(value: Value) -> Option<Vec<Option<String>>> {
    let tree = Tree::trusted_imported_value(value).ok()?;
    let arena = crate::Arena::new();
    let mut resolved = tree.document().in_arena(&arena);
    crate::resolve::resolve(&mut resolved, &crate::RenderOptions::default(), &arena);
    let mut out = Vec::new();
    for node in &*resolved.children {
        generated(node, &mut out);
    }
    Some(out)
}

fn heading_addrs(node: &crate::ast::Node<'_>, out: &mut Vec<usize>) {
    if matches!(node, crate::ast::Node::Heading(_)) {
        out.push(crate::resolve::order::addr(node));
    }
    node.for_each_child(&mut |child| heading_addrs(child, out));
}

fn generated(node: &crate::ast::Node<'_>, out: &mut Vec<Option<String>>) {
    if let crate::ast::Node::Heading(heading) = node {
        let id = heading
            .generated_id
            .filter(|_| heading.attrs.and_then(|attrs| attrs.id).is_none());
        out.push(id.map(str::to_owned));
    }
    node.for_each_child(&mut |child| generated(child, out));
}

fn collect<'v>(value: &'v Value, out: &mut Vec<&'v Map>) {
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

pub(in crate::api) fn visit_mut(value: &mut Value, f: &mut dyn FnMut(&mut Map)) {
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
fn slot_order(map: &Map) -> impl Iterator<Item = &str> {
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

fn set_id(heading: &mut Map, id: &str) {
    let attrs = heading.entry_or_insert_with("attrs".into(), || Value::Object(Map::new()));
    if let Some(Value::Object(attrs)) = attrs {
        attrs.insert("id".into(), Value::String(id.to_owned().into()));
    }
}
