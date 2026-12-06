//! A readback certificate for a forest of nested spans with literal brackets.

use crate::ast::{Attrs, Node};
use crate::import::value::Value as ImportedValue;
use crate::view::{Arr, V};
use std::collections::HashSet;

/// Every text leaf is `[ ` inside a span. Escaping that bracket prevents a
/// competing opener, while the restricted attributes cannot change the tree.
pub(super) fn bracket_texts<'t>(group: Arr<'t>) -> Vec<V<'t>> {
    if let Some(V::Imp(_) | V::Json(_)) = group.first() {
        return imported_bracket_texts(group);
    }
    let Some(V::Node(Node::Paragraph(paragraph))) = group.first() else {
        return Vec::new();
    };
    if group.len() != 1 || !plain_paragraph(paragraph) {
        return Vec::new();
    }
    let mut pending: Vec<_> = paragraph
        .children
        .iter()
        .map(|node| (node, false))
        .collect();
    let mut texts = Vec::new();
    let mut spans = 0;
    while let Some((node, inside)) = pending.pop() {
        match node {
            Node::Span(span) if plain_span(span) => {
                spans += 1;
                pending.extend(span.children.iter().map(|child| (child, true)));
            }
            Node::Text(value) if inside && plain_text(value) => texts.push(V::Node(node)),
            _ => return Vec::new(),
        }
    }
    if spans == 0 { Vec::new() } else { texts }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ForestKind {
    Paragraph,
    Span,
    Text,
}

fn imported_kind(node: V<'_>) -> Option<ForestKind> {
    match node.get("type")?.as_str()? {
        "paragraph" => Some(ForestKind::Paragraph),
        "span" => Some(ForestKind::Span),
        "text" => Some(ForestKind::Text),
        _ => None,
    }
}

fn imported_bracket_texts<'t>(group: Arr<'t>) -> Vec<V<'t>> {
    let Some(paragraph) = group.single() else {
        return Vec::new();
    };
    if imported_kind(paragraph) != Some(ForestKind::Paragraph)
        || !allowed_fields(paragraph, &["type", "children", "pos"])
    {
        return Vec::new();
    }
    let Some(children) = paragraph.get("children").and_then(V::as_array) else {
        return Vec::new();
    };
    let mut pending: Vec<_> = children.iter().map(|node| (node, false)).collect();
    let mut texts = Vec::new();
    let mut spans = 0;
    while let Some((node, inside)) = pending.pop() {
        match imported_kind(node) {
            Some(ForestKind::Span)
                if allowed_fields(node, &["type", "attrs", "children", "pos"])
                    && node.get("attrs").is_some_and(safe_imported_attrs) =>
            {
                let Some(children) = node.get("children").and_then(V::as_array) else {
                    return Vec::new();
                };
                spans += 1;
                pending.extend(children.iter().map(|child| (child, true)));
            }
            Some(ForestKind::Text)
                if inside
                    && allowed_fields(node, &["type", "value", "pos"])
                    && node.get("value").and_then(V::as_str) == Some("[ ") =>
            {
                texts.push(node);
            }
            _ => return Vec::new(),
        }
    }
    if spans == 0 { Vec::new() } else { texts }
}

fn allowed_fields(node: V<'_>, names: &[&str]) -> bool {
    match node {
        V::Imp(ImportedValue::Object(map)) => map.iter().all(|(key, value)| {
            names.contains(&key.as_str()) || matches!(value, ImportedValue::Null)
        }),
        V::Json(serde_json::Value::Object(map)) => map
            .iter()
            .all(|(key, value)| names.contains(&key.as_str()) || value.is_null()),
        _ => false,
    }
}

fn safe_imported_attrs(attrs: V<'_>) -> bool {
    if !allowed_fields(attrs, &["keyValues"]) {
        return false;
    }
    let Some(pairs) = attrs.get("keyValues").and_then(V::as_array) else {
        return false;
    };
    if pairs.is_empty() {
        return false;
    }
    let mut keys = HashSet::new();
    pairs.iter().all(|pair| {
        let Some(items) = pair.as_array() else {
            return false;
        };
        let (Some(key), Some(value)) = (
            items.get(0).and_then(V::as_str),
            items.get(1).and_then(V::as_str),
        ) else {
            return false;
        };
        items.len() == 2
            && super::super::attrs::is_key(key)
            && key
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
            && !matches!(key, "id" | "class" | "lang" | "dir")
            && keys.insert(key)
            && value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b' ' | b'\n'))
    })
}

fn plain_paragraph(paragraph: &crate::ast::Paragraph<'_>) -> bool {
    paragraph.attrs.is_none()
        && paragraph.caption.is_none()
        && paragraph.data.is_none()
        && paragraph.dir.is_none()
        && paragraph.lang.is_none()
        && paragraph.metadata.is_none()
        && paragraph.role.is_none()
        && paragraph.segments.is_none()
}

fn plain_span(span: &crate::ast::Span<'_>) -> bool {
    span.data.is_none()
        && span.dir.is_none()
        && span.lang.is_none()
        && span.metadata.is_none()
        && span.segments.is_none()
        && span.attrs.is_some_and(safe_attrs)
}

fn plain_text(value: &crate::ast::Text<'_>) -> bool {
    value.value == "[ "
        && value.attrs.is_none()
        && value.data.is_none()
        && value.dir.is_none()
        && value.lang.is_none()
        && value.metadata.is_none()
        && value.segments.is_none()
}

fn safe_attrs(attrs: &Attrs<'_>) -> bool {
    if attrs.id.is_some() || !attrs.classes.is_empty() || attrs.key_values.is_empty() {
        return false;
    }
    let mut keys = HashSet::new();
    attrs.key_values.iter().all(|&(key, value)| {
        super::super::attrs::is_key(key)
            && key
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
            && !matches!(key, "id" | "class" | "lang" | "dir")
            && keys.insert(key)
            && value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b' ')
    })
}
