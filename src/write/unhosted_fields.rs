//! C2-I-036, C2-W-117: `attrs`, `lang` and `dir` of a text or a non-breaking space have no spelling, nor have the
//! `data` (C2-A-193) and `metadata` of a text. They are taken out of the tree before the write and reported at their
//! own paths after it. So are the fields of an extension with a source that no attribute block holds: a loss beside a
//! node would keep the text behind it from its escapes.

use super::blocks::claimed_fence;
use super::located::{in_document_order, loss_entry};
use super::node::{
    caption, declares_identity, for_each_slot, id, is_standard_data, kind, list, pointer, s, span,
    ty,
};
use super::typed::for_each_owned_node_mut;
use crate::api::{ByteRange, Entry};
use crate::ast::NodeKind;
use crate::ast::owned::{Document, Node};
use crate::chars::is_language_tag;
use crate::view::V;
use std::collections::{HashMap, HashSet};

const FIELDS: [&str; 3] = ["attrs", "lang", "dir"];
/// Without them a text joins the text beside it, which the readback cannot tell from a lost node.
const TEXT_FIELDS: [&str; 2] = ["data", "metadata"];

/// Whether `node` may carry a field without a spelling: whether `carve.identity` has one depends on the document.
pub(super) fn holds(node: V<'_>, kind: NodeKind) -> bool {
    let has = |fields: &[&str]| fields.iter().any(|field| node.get(field).is_some());
    match kind {
        NodeKind::Text => has(&FIELDS) || has(&["metadata"]) || holds_foreign_data(node, false),
        NodeKind::NonBreakingSpace => has(&FIELDS),
        NodeKind::BlockExtension | NodeKind::InlineExtension => {
            (has(&["dir", "lang", "metadata"]) || holds_foreign_data(node, false))
                && !unspelled(node, false).is_empty()
        }
        _ => false,
    }
}

/// Whether `node` is written as its source form (C2-X-023).
fn has_source(node: V<'_>) -> bool {
    is_extension(node) && node.get("source").is_some()
}

/// The fields of `node` without a spelling, in the order of their losses.
fn unspelled(node: V<'_>, identity_v1: bool) -> Vec<&'static str> {
    let (all, text): (&[_], &[_]) = match kind(node) {
        NodeKind::Text => (&FIELDS, &TEXT_FIELDS),
        NodeKind::NonBreakingSpace => (&FIELDS, &[]),
        _ if !has_source(node) => (&[], &[]),
        // The attribute block of a source holds a language tag (C2-I-030) and the attributes.
        _ if s(node, "lang").is_none_or(is_language_tag) => (&["dir"], &TEXT_FIELDS),
        _ => (&["lang", "dir"], &TEXT_FIELDS),
    };
    let held = |field: &&str| match *field {
        "data" => holds_foreign_data(node, identity_v1),
        field => node.get(field).is_some(),
    };
    all.iter().chain(text).copied().filter(held).collect()
}

/// Takes `fields` out of an extension node.
macro_rules! strip_fields {
    ($node:expr, $fields:expr) => {
        for field in $fields {
            match *field {
                "lang" => $node.lang = None,
                "dir" => $node.dir = None,
                "data" => $node.data = None,
                _ => $node.metadata = None,
            }
        }
    };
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
    texts: HashMap<String, Vec<&'static str>>,
    /// C2-X-049: the extensions whose matcher is enabled. No claim gives such a field, so their source does not
    /// read back.
    unread: HashSet<String>,
}

impl Unhosted {
    pub(crate) fn of(doc: V<'_>, extensions: &[String]) -> Self {
        let mut found = Self {
            texts: HashMap::new(),
            unread: HashSet::new(),
        };
        let identity = declares_identity(doc);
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
            if has_source(node) {
                claims.push(Claim {
                    path: path.to_string(),
                    caption: None,
                    enabled: is_enabled(node, extensions),
                });
            }
            let fields = unspelled(node, identity);
            if !fields.is_empty() {
                found.texts.insert(path.to_string(), fields);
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
                Node::Text(n) => {
                    let Some(fields) = self.texts.get(path) else {
                        return false;
                    };
                    (n.attrs, n.lang, n.dir, n.metadata) = (None, None, None, None);
                    if fields.contains(&"data") {
                        n.data = None;
                    }
                }
                Node::NonBreakingSpace(n) if self.texts.contains_key(path) => {
                    (n.attrs, n.lang, n.dir) = (None, None, None);
                }
                Node::BlockExtension(n) => {
                    let fields = self.texts.get(path).map_or(&[][..], Vec::as_slice);
                    strip_fields!(n, fields);
                    if self.unread.contains(path) {
                        n.source = None;
                    }
                }
                Node::InlineExtension(n) => {
                    let fields = self.texts.get(path).map_or(&[][..], Vec::as_slice);
                    strip_fields!(n, fields);
                    if self.unread.contains(path) {
                        n.source = None;
                    }
                }
                _ => {}
            }
            false
        });
    }

    /// [`Unhosted::strip`] of the JSON form: calls `remove` with the path of a node and each of its fields to take out.
    pub(super) fn for_each_removal(&self, mut remove: impl FnMut(&str, &str)) {
        for (path, fields) in &self.texts {
            for field in fields {
                remove(path, field);
            }
        }
        for path in &self.unread {
            remove(path, "source");
        }
    }

    /// The losses of the write of the stripped tree, with one for each field of a node that it wrote.
    pub(crate) fn with_losses(&self, doc: V<'_>, mut entries: Vec<Entry>) -> Vec<Entry> {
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
        walk((doc, None), &mut String::new(), &mut |node, path, step| {
            if !step.claimed_caption && !step.is_written(&structures, &fields) {
                return false;
            }
            // The loss of an extension covers its fields.
            let is_covered = is_extension(node) && structures.contains(path);
            if let Some(fields) = self.texts.get(path).filter(|_| !is_covered) {
                losses.extend(field_losses(node, path, fields));
            }
            true
        });
        entries.splice(..0, losses);
        in_document_order(doc, entries)
    }
}

/// The losses of the fields of and below the nodes at the paths `hosts`, which the write never meets. `structures` holds the
/// paths of the extensions that are lost there.
pub(super) fn losses_below(
    doc: V<'_>,
    hosts: &HashSet<String>,
    structures: &HashSet<String>,
) -> Vec<Entry> {
    let found = Unhosted::of(doc, &[]);
    let (mut losses, mut host) = (Vec::new(), None::<String>);
    if found.texts.is_empty() {
        return losses;
    }
    walk((doc, None), &mut String::new(), &mut |node, path, step| {
        if hosts.contains(path) {
            host = Some(path.to_string());
        } else if !host.as_ref().is_some_and(|host| is_below(path, host)) {
            return true;
        } else if !step.is_written(structures, &HashSet::new()) {
            return false;
        }
        let is_covered = is_extension(node) && structures.contains(path);
        if let Some(fields) = found.texts.get(path).filter(|_| !is_covered) {
            losses.extend(field_losses(node, path, fields));
        }
        true
    });
    losses
}

/// The losses of the `fields` of the node at `path`.
pub(super) fn field_losses(
    node: V<'_>,
    path: &str,
    fields: &[&str],
) -> impl Iterator<Item = Entry> {
    let range = span(node).map(|(start_offset, end_offset)| ByteRange {
        start_offset,
        end_offset,
    });
    fields.iter().map(move |field| {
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
    has_source(node) && extensions.iter().any(|enabled| enabled == name)
}

/// The losses `values` in key values without those of an extension that is lost, or whose `attrs` are, and without
/// those of the document, which has the empty path.
pub(super) fn without_covered_values(
    doc: V<'_>,
    written: &[Entry],
    mut values: Vec<Entry>,
) -> Vec<Entry> {
    if values.is_empty() {
        return values;
    }
    let lost: HashSet<&str> = written
        .iter()
        .filter_map(|entry| {
            let path = entry.path.as_deref()?;
            if entry.code == "structure-unspellable" {
                Some(path)
            } else {
                path.strip_suffix("/attrs")
            }
        })
        .filter(|path| path.is_empty() || pointer(doc, path).is_some_and(is_extension))
        .collect();
    values.retain(|entry| {
        let owner = entry
            .path
            .as_deref()
            .and_then(|path| path.rsplit_once("/attrs/"));
        owner.is_none_or(|(owner, _)| !lost.contains(owner))
    });
    values
}

pub(super) fn is_extension(node: V<'_>) -> bool {
    kind(node) == NodeKind::BlockExtension
        || (kind(node) == NodeKind::InlineExtension
            && s(node, "name").is_some_and(|name| name.contains('.')))
}

/// The step from a node to one below it.
pub(super) struct Step<'a, 't> {
    pub(super) parent: V<'t>,
    pub(super) parent_path: String,
    pub(super) slot: &'a str,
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
pub(super) fn walk<'t>(
    (node, above): (V<'t>, Option<V<'t>>),
    path: &mut String,
    visit: &mut Visit<'_, 't>,
) {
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

/// Whether `node` holds `data` that the writer does not ignore.
pub(super) fn holds_foreign_data(node: V<'_>, identity_v1: bool) -> bool {
    let mut foreign = false;
    if let Some(data) = node.get("data") {
        data.each(&mut |name, _| foreign |= !is_standard_data(name, identity_v1));
    }
    foreign
}
