//! The claims around the node a claim pass reads. A transform may keep the
//! node it was given, which is not claimed again, and a claim whose result is
//! claimed again without end fails (C2-X-029, C2-X-050).

use super::{Error, Pass};
use crate::ast::NodeKind;
use crate::view::V;
use crate::write::node::{kind, list_has_span_marks, result_fields, skipped_in, trees_equal};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

/// C2-X-031: a reader refuses more nested qualified extensions than this.
const MAX_BUILT: usize = 32;

/// A node of the tree JSON.
pub(super) type JsonNode = Map<String, Value>;

/// Why a claim walk stops early.
pub(super) enum Halt {
    Error(Error),
    /// The result of the claim at this place of the chain cannot be claimed.
    Failed(usize, Reason),
}

/// Why the result of a claim cannot be claimed.
#[derive(Clone, Copy)]
pub(super) enum Reason {
    Endless,
    TooDeep,
}

impl Reason {
    const fn text(self) -> &'static str {
        match self {
            Self::Endless => "its result is claimed again without end",
            Self::TooDeep => "its result is nested too deep",
        }
    }
}

impl From<Error> for Halt {
    fn from(error: Error) -> Self {
        Self::Error(error)
    }
}

/// What a claim by host code adds to the chain.
pub(super) struct HostClaim {
    pub(super) extension: String,
    pub(super) source: Value,
    /// The declarations of the pass before the claim added its own.
    pub(super) used: usize,
}

impl HostClaim {
    /// Whether this claim of `core` is the same as one of `node`.
    fn is_of(&self, core: &JsonNode, source: V<'_>, node: V<'_>) -> bool {
        same_claim(V::from(&self.source), V::Map(core), source, node)
    }
}

/// A host claim whose result the pass is reading.
struct Link {
    claim: HostClaim,
    core: JsonNode,
    /// The claims since the last one of a source node, whose nodes transforms
    /// built; at most this many until `settled`.
    built: usize,
    settled: bool,
    /// The findings of the pass before the result was read.
    entries: usize,
}

struct FailedClaim {
    claim: HostClaim,
    core: JsonNode,
    reason: Reason,
}

/// The host claims whose results hold the node being read, and the failed ones.
#[derive(Default)]
pub(super) struct Chain {
    links: Vec<Link>,
    /// The keys of the claimable source nodes below the outermost claim.
    sources: Option<HashSet<String>>,
    /// Those in the outermost claim, by body: their copies have the same result.
    failed: HashMap<String, Vec<FailedClaim>>,
}

impl Chain {
    pub(super) const fn len(&self) -> usize {
        self.links.len()
    }

    /// Whether a claim with `source` is of a node that a claim around it was
    /// given, or of a copy of one.
    pub(super) fn repeats(&self, core: &JsonNode, source: V<'_>) -> bool {
        self.links
            .iter()
            .any(|link| link.claim.is_of(&link.core, source, V::Map(core)))
    }

    /// Why the claim is known to fail, if it is. Fails a claim around it if a
    /// transform built the node.
    pub(super) fn failed(
        &mut self,
        extension: &str,
        core: &JsonNode,
        source: V<'_>,
    ) -> Result<Option<Reason>, Halt> {
        let Some(last) = self.links.len().checked_sub(1) else {
            return Ok(None);
        };
        let known = self.failed.get(body(source)).and_then(|claims| {
            claims.iter().find(|failed| {
                failed.claim.extension == extension
                    && failed.claim.is_of(&failed.core, source, V::Map(core))
            })
        });
        let Some(reason) = known.map(|failed| failed.reason) else {
            return Ok(None);
        };
        self.settle();
        if !self.is_source(core) {
            return Err(Halt::Failed(self.source_at(last), reason));
        }
        Ok(Some(reason))
    }

    /// Ends the walk at its depth cap. Fails a claim whose result holds the
    /// results of claims of built nodes; a deep source keeps its core nodes.
    pub(super) fn too_deep(&mut self) -> Result<(), Halt> {
        let Some(last) = self.links.len().checked_sub(1) else {
            return Ok(());
        };
        self.settle();
        if self.links.last().is_some_and(|link| link.built == 0) {
            return Ok(());
        }
        Err(Halt::Failed(self.source_at(last), Reason::TooDeep))
    }

    fn push(&mut self, link: Link) -> Result<(), Halt> {
        let at = self.links.len();
        let built = self.links.last().map_or(0, |outer| outer.built + 1);
        self.links.push(Link {
            built,
            settled: at == 0,
            ..link
        });
        if at == 0 {
            self.sources = None;
            self.failed.clear();
        }
        if built < MAX_BUILT {
            return Ok(());
        }
        self.settle();
        if self.links.last().is_none_or(|link| link.built < MAX_BUILT) {
            return Ok(());
        }
        Err(Halt::Failed(self.source_at(at), Reason::Endless))
    }

    /// The last claim up to `at` whose node stands in the source.
    fn source_at(&self, at: usize) -> usize {
        self.links
            .iter()
            .take(at + 1)
            .rposition(|link| link.built == 0)
            .unwrap_or(0)
    }

    /// Counts the built nodes along the chain.
    fn settle(&mut self) {
        let from = self
            .links
            .iter()
            .rposition(|link| link.settled)
            .map_or(0, |at| at + 1);
        let mut built = from
            .checked_sub(1)
            .and_then(|at| self.links.get(at))
            .map_or(0, |link| link.built);
        for at in from..self.links.len() {
            let Some(link) = self.links.get_mut(at) else {
                return;
            };
            let core = std::mem::take(&mut link.core);
            built = if self.is_source(&core) { 0 } else { built + 1 };
            if let Some(link) = self.links.get_mut(at) {
                link.core = core;
                link.built = built;
                link.settled = true;
            }
        }
    }

    /// Whether `node` is a node of the source below the outermost claim, or a
    /// copy of one. There are finitely many, and none is claimed inside its
    /// own result, so claims of them end.
    fn is_source(&mut self, node: &JsonNode) -> bool {
        let Some(root) = self.links.first() else {
            return false;
        };
        self.sources
            .get_or_insert_with(|| {
                let mut keys = HashSet::new();
                V::Map(&root.core).each(&mut |_, child| add_claimable(child, &mut keys));
                keys
            })
            .contains(&in_file(V::Map(node), key(V::Map(node))))
    }
}

impl Pass<'_> {
    /// Puts the claim of `core` on the chain.
    pub(super) fn enter(&mut self, core: JsonNode, claim: HostClaim) -> Result<(), Halt> {
        self.chain.push(Link {
            claim,
            core,
            built: 0,
            settled: false,
            entries: self.entries.len(),
        })
    }

    /// Takes the claim at `at` off the chain once its result is read. Gives
    /// the core node back if the result cannot be claimed, which is reported.
    pub(super) fn leave(
        &mut self,
        at: usize,
        read: Result<(), Halt>,
    ) -> Result<Option<JsonNode>, Halt> {
        self.chain.links.truncate(at + 1);
        let link = self.chain.links.pop();
        match (read, link) {
            (Err(Halt::Failed(failed, reason)), Some(link)) if failed == at => {
                self.entries.truncate(link.entries);
                self.used.truncate(link.claim.used);
                self.fail_result(&link.claim.extension, reason);
                self.chain
                    .failed
                    .entry(body(V::from(&link.claim.source)).to_owned())
                    .or_default()
                    .push(FailedClaim {
                        claim: link.claim,
                        core: link.core.clone(),
                        reason,
                    });
                Ok(Some(link.core))
            }
            (read, _) => read.map(|()| None),
        }
    }

    pub(super) fn fail_result(&mut self, extension: &str, reason: Reason) {
        self.fail(
            "extension-transform-failed",
            &format!(
                "The extension {extension} transform failed: {}; the core source node was retained",
                reason.text()
            ),
        );
    }
}

fn body(source: V<'_>) -> &str {
    source.get("body").and_then(V::as_str).unwrap_or("")
}

/// Whether two claims have the same record (C2-X-024) and equal nodes
/// (C2-A-161), not from two files.
fn same_claim(a_source: V<'_>, a: V<'_>, b_source: V<'_>, b: V<'_>) -> bool {
    trees_equal(a_source, b_source)
        && (a.pos().is_none() || b.pos().is_none() || file(a) == file(b))
        && trees_equal(a, b)
        // `trees_equal` takes a decorative image for one with an empty `alt`.
        && key(a) == key(b)
}

fn file(node: V<'_>) -> Option<&str> {
    node.pos()?.get("file")?.as_str()
}

fn add_claimable(value: V<'_>, keys: &mut HashSet<String>) {
    if let Some(items) = value.as_array() {
        items.iter().for_each(|item| add_claimable(item, keys));
        return;
    }
    if matches!(
        value.get("type").and_then(V::as_str),
        Some("code_block" | "div" | "inline_extension" | "leaf_extension")
    ) {
        let key = key(value);
        keys.insert(in_file(value, key.clone()));
        keys.insert(key);
    }
    value.each(&mut |_, child| add_claimable(child, keys));
}

/// As in `same_claim`, a node with a position stands for those of its file only.
fn in_file(node: V<'_>, key: String) -> String {
    match node.pos() {
        Some(_) => format!("{:?}@{key}", file(node)),
        None => key,
    }
}

/// The JSON of a node without source geometry and resolved fields
/// (C2-A-162), adjacent texts as one (C2-A-040).
fn key(node: V<'_>) -> String {
    let mut out = String::new();
    write_key(&mut out, node, false);
    out
}

fn write_key(out: &mut String, value: V<'_>, span_marks: bool) {
    if let Some(items) = value.as_array() {
        out.push('[');
        let mut joined = String::new();
        for item in items {
            if let Some(text) = plain_text(item) {
                joined.push_str(text);
                continue;
            }
            write_text(out, &mut joined);
            write_key(out, item, span_marks);
            out.push(',');
        }
        write_text(out, &mut joined);
        out.push(']');
    } else if value.is_object() {
        let fields = result_fields(value);
        let inner = if kind(value) == NodeKind::Table {
            list_has_span_marks(value)
        } else {
            span_marks
        };
        out.push('{');
        value.each(&mut |name, child| {
            if !skipped_in(value, fields, name, inner) {
                out.push_str(name);
                out.push(':');
                write_key(out, child, inner);
                out.push(',');
            }
        });
        out.push('}');
    } else {
        out.push_str(&value.to_string());
    }
}

fn write_text(out: &mut String, joined: &mut String) {
    if !joined.is_empty() {
        out.extend([&format!("{joined:?}"), ","]);
        joined.clear();
    }
}

/// The text of a text node without further fields.
fn plain_text(node: V<'_>) -> Option<&str> {
    let fields = result_fields(node);
    let mut plain = node.get("type")? == "text";
    node.each(&mut |name, _| {
        plain &= matches!(name, "type" | "value") || skipped_in(node, fields, name, false);
    });
    plain.then(|| node.get("value")?.as_str())?
}
