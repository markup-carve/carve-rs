//! C2-W-167: Carve source has no place for the extension list of a document, so a declaration that the written source
//! does not give back is a loss.

use super::located::loss_entry;
use super::node::{s, ty};
use super::unhosted_fields::{Step, is_extension, walk};
use crate::api::{Entry, ExtensionDeclaration};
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
