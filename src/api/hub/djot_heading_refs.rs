//! carve#7221, carve-rs#5164: a Djot reference that names a heading points
//! at the id the Carve renderer gives that heading, not at the jotdown id.
//! Each referenced heading carries a marker id through the HTML bridge; the
//! finished tree is resolved and the marked links take the native id.

use crate::import::value::{Map, Value};
use crate::jotdown::{
    AttributeKind, AttributeValue, Attributes, Container, Event, LinkType, SpanLinkType,
};
use std::collections::HashMap;

#[derive(Default)]
pub(crate) struct Refs {
    /// The jotdown id behind each marker id, the fallback for the generated one.
    targets: HashMap<String, String>,
}

/// The target of a link to a heading whose id is generated; a link to an authored id
/// keeps it, even when an earlier heading generated the same id (carve-rs#5540).
fn generated_heading_target<'e>(event: &'e Event<'_>) -> Option<&'e str> {
    match event {
        Event::Start(
            Container::Link(dst, LinkType::Span(SpanLinkType::Heading { authored: false })),
            _,
        )
        | Event::Start(Container::Image(dst, SpanLinkType::Heading { authored: false }), _) => {
            dst.strip_prefix('#')
        }
        _ => None,
    }
}

/// Whether djot.js reads an id here; an empty one is none.
fn has_id(attrs: &Attributes<'_>) -> bool {
    attrs
        .get_value("id")
        .is_some_and(|id| id.parts().any(|part| !part.is_empty()))
}

/// Gives each heading a reference names a marker id and points those links at it.
/// A heading with an authored id keeps it, and so do its links.
pub(super) fn mark(events: &mut [Event<'_>], input: &str) -> Option<Refs> {
    let mut by_id: HashMap<String, Option<String>> = events
        .iter()
        .filter_map(generated_heading_target)
        .map(|id| (id.to_owned(), None))
        .collect();
    if by_id.is_empty() {
        return None;
    }
    let mut prefix = String::from("carve-djot-heading-ref-");
    while input.contains(&prefix) {
        prefix.push('-');
    }
    let mut refs = Refs::default();
    // A section that opens at a heading holds its id.
    let mut section = None;
    for event in events.iter_mut() {
        if let Event::Start(Container::Section { .. }, attrs) = event {
            section = Some(attrs);
            continue;
        }
        let Event::Start(
            Container::Heading {
                id,
                has_section: true,
                ..
            },
            attrs,
        ) = event
        else {
            continue;
        };
        let section = section.take();
        if has_id(attrs) || section.as_deref().is_some_and(has_id) {
            continue;
        }
        let Some(slot @ None) = by_id.get_mut(id.as_ref()) else {
            continue;
        };
        let marker = format!("{prefix}{}", refs.targets.len());
        section.unwrap_or(attrs).push((
            AttributeKind::Pair { key: "id".into() },
            AttributeValue::from(marker.clone()),
        ));
        refs.targets.insert(marker.clone(), id.to_string());
        *slot = Some(marker);
    }
    for event in events.iter_mut() {
        let dst = match event {
            Event::Start(
                Container::Link(dst, LinkType::Span(SpanLinkType::Heading { authored: false })),
                _,
            )
            | Event::Start(Container::Image(dst, SpanLinkType::Heading { authored: false }), _)
            | Event::End(Container::Image(dst, SpanLinkType::Heading { authored: false })) => dst,
            _ => continue,
        };
        if let Some(Some(marker)) = dst.strip_prefix('#').and_then(|id| by_id.get(id)) {
            *dst = format!("#{marker}").into();
        }
    }
    (!refs.targets.is_empty()).then_some(refs)
}

/// Removes the marker ids and rewrites each marked link to its heading's final id.
pub(crate) fn restore(tree: &mut Value, refs: &Refs) {
    let mut marked = Vec::new();
    let mut at = 0usize;
    crate::api::import::heading_ids::visit_mut(tree, &mut |heading| {
        if let Some(marker) = take_marker(heading, refs) {
            marked.push((at, marker));
        }
        at += 1;
    });
    let generated = generated_ids(tree);
    let mut ids: HashMap<&str, String> = HashMap::new();
    for (at, marker) in &marked {
        if let Some(Some(id)) = generated.get(*at) {
            ids.insert(marker.as_str(), id.clone());
        }
    }
    rewrite_links(tree, &|marker| {
        let old = refs.targets.get(marker)?;
        Some(
            ids.get(marker)
                .cloned()
                .unwrap_or_else(|| old.replace('\0', "\u{FFFD}")),
        )
    });
}

fn take_marker(heading: &mut Map, refs: &Refs) -> Option<String> {
    let Some(Value::Object(attrs)) = heading.get_mut("attrs") else {
        return None;
    };
    let marker = attrs.get("id").and_then(Value::as_str)?;
    if !refs.targets.contains_key(marker) {
        return None;
    }
    let marker = marker.to_owned();
    attrs.remove("id");
    if attrs.len() == 0 {
        heading.remove("attrs");
    }
    Some(marker)
}

/// C2-B-218: the written source holds U+FFFD for NUL, so the ids are allocated on that text.
fn generated_ids(tree: &Value) -> Vec<Option<String>> {
    let mut copy = tree.clone();
    replace_nul(&mut copy);
    crate::api::import::heading_ids::native_generated(copy).unwrap_or_default()
}

fn replace_nul(value: &mut Value) {
    match value {
        Value::String(s) if s.contains('\0') => *s = s.replace('\0', "\u{FFFD}"),
        Value::Array(items) => items.iter_mut().for_each(replace_nul),
        Value::Object(map) => map.values_mut().for_each(replace_nul),
        _ => {}
    }
}

fn rewrite_links(value: &mut Value, target: &dyn Fn(&str) -> Option<String>) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(|v| rewrite_links(v, target)),
        Value::Object(map) => {
            let destination = match map.get("type").and_then(Value::as_str) {
                Some("link") => Some("href"),
                Some("image") => Some("src"),
                _ => None,
            };
            if let Some(field) = destination
                && let Some(id) = map
                    .get(field)
                    .and_then(Value::as_str)
                    .and_then(|href| href.strip_prefix('#'))
                    .and_then(target)
            {
                map.insert(field.into(), Value::String(format!("#{id}")));
            }
            map.values_mut().for_each(|v| rewrite_links(v, target));
        }
        _ => {}
    }
}
