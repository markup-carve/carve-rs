//! C2-I-036, C2-W-117: `attrs`, `lang` and `dir` of a text or a non-breaking space have no spelling. They are taken
//! out of the tree before the write and reported at their own paths after it.

use super::blocks::claimed_fence;
use super::entry::source_forms;
use super::located::{in_document_order, loss_entry};
use super::node::{caption, for_each_slot, id, kind, list, pointer, s, span, ty};
use super::typed::for_each_owned_node_mut;
use super::{Pool, Settings};
use crate::api::{ByteRange, Entry};
use crate::ast::NodeKind;
use crate::ast::owned::{Document, Node};
use crate::view::V;
use std::collections::HashSet;

const FIELDS: [&str; 3] = ["attrs", "lang", "dir"];

/// Whether `node` carries a field that only an attribute block spells, and hosts none.
pub(super) fn holds(node: V<'_>, kind: NodeKind) -> bool {
    matches!(kind, NodeKind::Text | NodeKind::NonBreakingSpace)
        && FIELDS.iter().any(|field| node.get(field).is_some())
}

/// An extension with a source form around a node.
struct Claim {
    path: String,
    /// The caption that the node stands in where the write takes it beside the source.
    caption: Option<String>,
    /// Without its matcher it is written as its source and its fallback is not read (C2-X-023), which ends the
    /// effect of a field on the claims around it.
    enabled: bool,
}

/// What a tree holds that the writer does not see, by path.
pub(crate) struct Unhosted {
    texts: HashSet<String>,
    /// C2-X-049: the extensions whose matcher is enabled. No claim gives such a field, so their source does not
    /// read back.
    unread: HashSet<String>,
}

impl Unhosted {
    pub(crate) fn of(doc: V<'_>, extensions: &[String]) -> Self {
        let mut found = Self {
            texts: HashSet::new(),
            unread: HashSet::new(),
        };
        let mut claims: Vec<Claim> = Vec::new();
        walk((doc, None), &mut String::new(), &mut |node, path, step| {
            if step.is_resolved() {
                return false;
            }
            claims.retain(|claim| is_below(path, &claim.path));
            for claim in &mut claims {
                if claim.caption.as_ref().is_some_and(|at| !is_below(path, at)) {
                    claim.caption = None;
                }
            }
            if step.claimed_caption
                && let Some(owner) = claims.last_mut()
            {
                owner.caption = Some(path.to_string());
            }
            if is_extension(node) && node.get("source").is_some() {
                claims.push(Claim {
                    path: path.to_string(),
                    caption: None,
                    enabled: is_enabled(node, extensions),
                });
            }
            if holds(node, kind(node)) {
                found.texts.insert(path.to_string());
                let outside_caption = claims.iter().rev().filter(|claim| claim.caption.is_none());
                let unread = outside_caption.take_while(|claim| claim.enabled);
                found.unread.extend(unread.map(|claim| claim.path.clone()));
            }
            true
        });
        found
    }

    pub(crate) fn strip(&self, doc: &mut Document) {
        for_each_owned_node_mut(doc, &mut |node, path| {
            match node {
                Node::Text(n) if self.texts.contains(path) => {
                    (n.attrs, n.lang, n.dir) = (None, None, None);
                }
                Node::NonBreakingSpace(n) if self.texts.contains(path) => {
                    (n.attrs, n.lang, n.dir) = (None, None, None);
                }
                Node::BlockExtension(n) if self.unread.contains(path) => n.source = None,
                Node::InlineExtension(n) if self.unread.contains(path) => n.source = None,
                _ => {}
            }
            false
        });
    }

    /// [`Unhosted::strip`] of the JSON form: calls `remove` with the path of each node and its fields to take out.
    pub(super) fn for_each_removal(&self, mut remove: impl FnMut(&str, &[&str])) {
        for path in &self.texts {
            remove(path, &FIELDS);
        }
        for path in &self.unread {
            remove(path, &["source"]);
        }
    }

    /// The losses of the write of the tree `stripped`, with one for each field of a node that it wrote.
    pub(crate) fn with_losses<'t>(
        &self,
        doc: V<'_>,
        (stripped, pool): (V<'t>, &'t Pool),
        settings: &Settings,
        mut entries: Vec<Entry>,
    ) -> Vec<Entry> {
        let paths = |code: &str| -> HashSet<String> {
            entries
                .iter()
                .filter(|entry| entry.code == code)
                .filter_map(|entry| entry.path.clone())
                .collect()
        };
        let structures = paths("structure-unspellable");
        let fields = paths("field-unspellable");
        let mut losses = Vec::new();
        let mut is_source = None;
        // The last extension that was looked at, and whether the write gives its source form.
        let mut last = (String::new(), false);
        let mut keeps_source = |path: &str| {
            if last.0 != path {
                let is_source =
                    is_source.get_or_insert_with(|| source_forms(stripped, pool, settings));
                last = (
                    path.to_string(),
                    pointer(stripped, path).is_some_and(is_source),
                );
            }
            last.1
        };
        walk((doc, None), &mut String::new(), &mut |node, path, step| {
            if !step.claimed_caption
                && (!step.is_written(&structures, &fields)
                    || (is_extension(step.parent) && keeps_source(&step.parent_path)))
            {
                return false;
            }
            if self.texts.contains(path) {
                losses.extend(field_losses(node, path));
            }
            true
        });
        entries.splice(..0, losses);
        in_document_order(doc, entries)
    }
}

fn field_losses(node: V<'_>, path: &str) -> impl Iterator<Item = Entry> {
    let range = span(node).map(|(start_offset, end_offset)| ByteRange {
        start_offset,
        end_offset,
    });
    FIELDS
        .into_iter()
        .filter(move |field| node.get(field).is_some())
        .map(move |field| {
            let message = format!(
                "Carve source cannot spell field {field} of a {} node here",
                ty(node)
            );
            loss_entry(
                "field-unspellable",
                message,
                format!("{path}/{field}"),
                range,
            )
        })
}

fn is_below(path: &str, above: &str) -> bool {
    path.strip_prefix(above)
        .is_some_and(|rest| rest.starts_with('/'))
}

/// Whether the write claims the source form of `node` again (C2-X-005).
fn is_enabled(node: V<'_>, extensions: &[String]) -> bool {
    let name = s(node, "name").unwrap_or("");
    is_extension(node)
        && node.get("source").is_some()
        && extensions.iter().any(|enabled| enabled == name)
}

fn is_extension(node: V<'_>) -> bool {
    kind(node) == NodeKind::BlockExtension
        || (kind(node) == NodeKind::InlineExtension
            && s(node, "name").is_some_and(|name| name.contains('.')))
}

/// The step from a node to one below it.
struct Step<'a, 't> {
    parent: V<'t>,
    parent_path: String,
    slot: &'a str,
    /// C2-X-082: the caption of a claimed code block, which is written beside the source form of the claim.
    claimed_caption: bool,
}

impl Step<'_, '_> {
    /// Whether the slot holds what an include resolved to, which is neither written nor compared.
    fn is_resolved(&self) -> bool {
        kind(self.parent) == NodeKind::Include && self.slot == "children"
    }

    /// Whether the source holds the slot, by the paths of the lost nodes and fields.
    fn is_written(&self, structures: &HashSet<String>, fields: &HashSet<String>) -> bool {
        if self.slot.starts_with("metadata") {
            return false;
        }
        if self.is_resolved() {
            return false;
        }
        if kind(self.parent) == NodeKind::Include {
            return true;
        }
        if is_extension(self.parent) {
            let written = match list(self.parent, "fallback") {
                Some(_) => "fallback",
                None => "children",
            };
            return structures.contains(&self.parent_path) && self.slot == written;
        }
        !fields.contains(&format!("{}/{}", self.parent_path, self.slot))
    }
}

type Visit<'v, 't> = dyn FnMut(V<'t>, &str, &Step<'_, 't>) -> bool + 'v;

/// Visits every node below `node`, which `above` holds, with its path, and the nodes below that one where `visit`
/// returns true. The caption of a claimed code block is visited in any case.
fn walk<'t>((node, above): (V<'t>, Option<V<'t>>), path: &mut String, visit: &mut Visit<'_, 't>) {
    let claimed = above.is_some_and(|above| is_claimed(node, above));
    for_each_slot(node, true, &mut |nodes, slot, single| {
        for (index, child) in nodes.iter().enumerate() {
            let len = path.len();
            path.push('/');
            path.push_str(slot);
            if !single {
                path.push('/');
                path.push_str(&index.to_string());
            }
            let step = Step {
                parent: node,
                parent_path: path.get(..len).unwrap_or("").to_string(),
                slot,
                claimed_caption: claimed && slot == "caption",
            };
            if visit(child, path, &step) {
                walk((child, Some(node)), path, visit);
            } else if slot == "fallback" && is_claimed(child, node) {
                walk_caption(child, path, visit);
            }
            path.truncate(len);
        }
    });
}

/// Whether `node` is the captioned code block that `above` claims.
fn is_claimed(node: V<'_>, above: V<'_>) -> bool {
    claimed_fence(above).is_some_and(|code| id(code) == id(node))
}

fn walk_caption<'t>(code: V<'t>, path: &mut String, visit: &mut Visit<'_, 't>) {
    let Some(found) = caption(code) else { return };
    let len = path.len();
    path.push_str("/caption");
    let step = Step {
        parent: code,
        parent_path: path.get(..len).unwrap_or("").to_string(),
        slot: "caption",
        claimed_caption: true,
    };
    if visit(found, path, &step) {
        walk((found, Some(code)), path, visit);
    }
    path.truncate(len);
}
