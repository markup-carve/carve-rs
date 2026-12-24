//! C2-X-049: the claim of a bundle for an extension that holds one only the host can claim. The bundles leave that one
//! as a core node, so the comparison with the supplied node steps over it.

use super::extension::same_nodes;
use super::node::{classes, s};
use crate::api::standard::plain_text;
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::node::kind;

/// Whether `node` and `claim` agree outside the extensions that no bundle claims.
pub(super) fn agree(node: V<'_>, claim: V<'_>) -> bool {
    let mut names = Vec::new();
    collect_unclaimed(claim, &mut names);
    same(node, claim, &names)
}

/// The name of the core extension `node`, which a claim leaves for the host.
fn unclaimed(node: V<'_>) -> Option<&str> {
    s(node, "name").filter(|name| kind(node) == NodeKind::InlineExtension && !name.contains('.'))
}

fn collect_unclaimed<'a>(claim: V<'a>, names: &mut Vec<&'a str>) {
    names.extend(unclaimed(claim));
    for_each_value(claim, &mut |field, value| {
        if field != "fallback" {
            collect_unclaimed(value, names);
        }
    });
}

fn for_each_value<'a>(value: V<'a>, visit: &mut dyn FnMut(&str, V<'a>)) {
    if let Some(items) = value.as_array() {
        items.iter().for_each(|item| visit("", item));
    } else if value.is_object() {
        value.each(&mut |field, value| visit(field, value));
    }
}

/// Whether `value` holds what a bundle left for the host: a core extension, or its span in a fallback (C2-A-124).
fn is_open(value: V<'_>, names: &[&str]) -> bool {
    let named = |class: &str| {
        class
            .strip_prefix("ext-")
            .is_some_and(|n| names.contains(&n))
    };
    unclaimed(value).is_some()
        || (kind(value) == NodeKind::Span && classes(value).first().is_some_and(|c| named(c)))
}

fn holds_open(value: V<'_>, names: &[&str]) -> bool {
    let mut found = value.is_object() && is_open(value, names);
    for_each_value(value, &mut |_, inner| {
        found = found || holds_open(inner, names);
    });
    found
}

fn same(node: V<'_>, claim: V<'_>, names: &[&str]) -> bool {
    if !holds_open(claim, names) {
        return same_nodes(node, claim);
    }
    if let (Some(own), Some(read)) = (node.as_array(), claim.as_array()) {
        return same_lists(own, read, names);
    }
    if let Some(name) = unclaimed(claim) {
        let source = node.get("source").and_then(|source| s(source, "name"));
        return kind(node) == NodeKind::InlineExtension && source == Some(name);
    }
    let mut equal = node.is_object();
    claim.each(&mut |field, value| {
        let own = || node.get(field).is_some_and(|own| same(own, value, names));
        equal = equal && (is_place(field) || own());
    });
    node.each(&mut |field, _| equal = equal && (is_place(field) || claim.get(field).is_some()));
    equal
}

fn is_place(field: &str) -> bool {
    matches!(field, "pos" | "segments")
}

/// The host can give any nodes as a fallback, which join the text beside them, so only the text before the first and
/// behind the last of them is compared there.
fn same_lists(own: Arr<'_>, read: Arr<'_>, names: &[&str]) -> bool {
    let in_fallback = |n: V<'_>| unclaimed(n).is_none() && is_open(n, names);
    let Some(first) = read.iter().position(in_fallback) else {
        let mut pairs = own.iter().zip(read.iter());
        return own.len() == read.len() && pairs.all(|(own, read)| same(own, read, names));
    };
    let last = read.iter().rev().position(in_fallback).unwrap_or(0);
    let text = |from: usize, to: usize| {
        let nodes = read.slice(from, to).unwrap_or_else(Arr::empty);
        plain_text(&nodes.iter().map(V::to_value).collect::<Vec<_>>())
    };
    let whole = plain_text(&own.iter().map(V::to_value).collect::<Vec<_>>());
    whole.starts_with(&text(0, first)) && whole.ends_with(&text(read.len() - last, read.len()))
}
