//! C2-W-167: Carve source has no place for the extension list of a document, so a declaration that the written source
//! does not give back is a loss.

use super::located::loss_entry;
use super::node::{s, ty};
use super::unhosted_fields::{Step, is_extension, walk};
use crate::api::{Entry, ExtensionDeclaration};
use crate::ast::owned::{ExtensionSource, Node};
use crate::ast::preorder::{View, Walk};
use crate::view::V;
use std::collections::HashSet;

/// Whether the writer ignores the data namespace that `entry` declares (C2-A-193, C2-A-214).
fn is_ignored(entry: &ExtensionDeclaration) -> bool {
    super::node::is_standard_data(&entry.name, false)
        || (entry.name == "carve.range" && entry.version == "1")
}

/// The declarations of the `list` of a document that can be lost.
pub(crate) fn reportable(list: Option<&[ExtensionDeclaration]>) -> Vec<&ExtensionDeclaration> {
    list.into_iter()
        .flatten()
        .filter(|entry| !is_ignored(entry))
        .collect()
}

/// [`written_names`] for the `declared` extensions, read from the nodes alone. `None` where a declared extension has
/// only nodes that this cannot decide: below a fallback, without a record, or in a write with losses.
pub(crate) fn plainly_written<'d>(
    nodes: &[Node],
    declared: &[&'d ExtensionDeclaration],
    entries: &[Entry],
    gives: impl Fn(&str, &str) -> bool,
) -> Option<HashSet<&'d str>> {
    let has_losses = entries.iter().any(|entry| {
        matches!(
            entry.code.as_str(),
            "structure-unspellable" | "field-unspellable"
        )
    });
    let mut open: HashSet<&str> = declared.iter().map(|entry| entry.name.as_str()).collect();
    let mut names = HashSet::new();
    let mut undecided = HashSet::new();
    // The state tells whether the node stands below a fallback.
    let mut walk = Walk::new(nodes, false);
    while !open.is_empty()
        && let Some((node, below)) = walk.next()
    {
        if let Some(extension) = Extension::of(node) {
            if let Some(name) = open.get(extension.name).copied() {
                let is_written = !(has_losses || below)
                    && extension.is_qualified
                    && extension
                        .source
                        .is_some_and(|source| gives(name, source.name.as_str()));
                if is_written {
                    open.remove(name);
                    names.insert(name);
                } else {
                    undecided.insert(name);
                }
            }
            walk.list(extension.fallback, true);
        }
        // The walk leaves out this slot of a citation.
        if let Node::Citation(citation) = node
            && let Some(locator) = &citation.locator
        {
            walk.list(&locator.children, below);
        }
        walk.enter(node, View::Shown, &below);
    }
    undecided.is_subset(&names).then_some(names)
}

/// What an extension node tells about its source form.
struct Extension<'t> {
    name: &'t str,
    source: Option<&'t ExtensionSource>,
    fallback: &'t [Node],
    /// As [`is_extension`].
    is_qualified: bool,
}

impl<'t> Extension<'t> {
    fn of(node: &'t Node) -> Option<Self> {
        match node {
            Node::BlockExtension(node) => Some(Self {
                name: node.name.as_str(),
                source: node.source.as_ref(),
                fallback: &node.fallback,
                is_qualified: true,
            }),
            Node::InlineExtension(node) => Some(Self {
                name: node.name.as_str(),
                source: node.source.as_ref(),
                fallback: node.fallback.as_deref().unwrap_or_default(),
                is_qualified: node.name.as_str().contains('.'),
            }),
            _ => None,
        }
    }
}

/// The names of the extensions whose nodes `doc` was written with in their source form (C2-X-023), by the `entries` of
/// that write. `gives` tells whether the reader makes a node of an extension from a source name. The nodes that an
/// include resolved to stand in the source of its file.
pub(crate) fn written_names(
    doc: V<'_>,
    entries: &[Entry],
    gives: impl Fn(&str, &str) -> bool,
) -> HashSet<String> {
    let mut structures = HashSet::new();
    let mut fields = HashSet::new();
    for entry in entries {
        match (entry.code.as_str(), entry.path.as_deref()) {
            ("structure-unspellable", Some(path)) => structures.insert(path),
            ("field-unspellable", Some(path)) => fields.insert(path),
            _ => false,
        };
    }
    let mut names = HashSet::new();
    walk((doc, None), &mut String::new(), &mut |node, path, step| {
        if fields.contains(path) || !is_written_slot(step, &structures) {
            return false;
        }
        let is_lost = structures.contains(path);
        if is_extension(node)
            && !is_lost
            && let Some(name) = s(node, "name")
            && let Some(source) = source_name(node, step)
            && gives(name, source)
        {
            names.insert(name.to_string());
        }
        // A lost include leaves nothing that could be read.
        !(is_lost && ty(node) == "include")
    });
    names
}

/// The source name that `node` was written with. The body of tabs holds each of its tabs, also one without a record.
fn source_name<'t>(node: V<'t>, step: &Step<'_, '_>) -> Option<&'t str> {
    if let Some(source) = node.get("source") {
        return Some(s(source, "name").unwrap_or(""));
    }
    let is_tab =
        s(node, "name") == Some("carve.tab") && s(step.parent, "name") == Some("carve.tabs");
    (is_tab && step.parent.get("source").is_some()).then_some("")
}

/// Whether the written source holds the slot of `step`, in its own form or in the source form of an extension.
fn is_written_slot(step: &Step<'_, '_>, structures: &HashSet<&str>) -> bool {
    if step.slot.starts_with("metadata") {
        return false;
    }
    if !is_extension(step.parent) {
        return true;
    }
    // The fallback of an extension holds no extension node.
    if structures.contains(step.parent_path.as_str()) {
        step.slot == "children" && step.parent.get("fallback").is_none()
    } else {
        step.slot != "fallback"
    }
}

/// The one entry for the whole list.
pub(crate) fn list_loss() -> Entry {
    loss_entry(
        "field-unspellable",
        "Carve source cannot spell the document extensions".into(),
        "/extensions".into(),
        None,
    )
}
