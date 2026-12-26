//! The claims around the node a claim pass reads. A transform may keep the
//! node it was given, which is not claimed again, and a claim whose result is
//! claimed again without end fails (C2-X-029, C2-X-050).

use super::{Error, Pass};
use crate::ast::NodeKind;
use crate::view::V;
use crate::write::node::{kind, list_has_span_marks, result_fields, skipped_in, trees_equal};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

/// C2-X-031: a reader refuses more nested qualified extensions than this.
const MAX_BUILT: usize = 32;

type Node = Map<String, Value>;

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

/// A host claim whose result the pass is reading.
struct Link {
    claim: HostClaim,
    core: Node,
    /// The claims since the last one of a source node, whose nodes transforms
    /// built; at most this many until `settled`.
    built: usize,
    settled: bool,
    /// The findings of the pass before the result was read.
    entries: usize,
}

struct FailedClaim {
    claim: HostClaim,
    core: Node,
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
    pub(super) fn repeats(&self, core: &Node, source: &Value) -> bool {
        self.links
            .iter()
            .any(|link| same_claim(&link.claim.source, &link.core, source, core))
    }

    /// Why the claim is known to fail, if it is. Fails a claim around it if a
    /// transform built the node.
    pub(super) fn failed(
        &mut self,
        extension: &str,
        core: &Node,
        source: &Value,
    ) -> Result<Option<Reason>, Halt> {
        let Some(last) = self.links.len().checked_sub(1) else {
            return Ok(None);
        };
        let known = self.failed.get(body(source)).and_then(|claims| {
            claims.iter().find(|failed| {
                failed.claim.extension == extension
                    && same_claim(&failed.claim.source, &failed.core, source, core)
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
    fn is_source(&mut self, node: &Node) -> bool {
        let Some(root) = self.links.first() else {
            return false;
        };
        self.sources
            .get_or_insert_with(|| {
                let mut keys = HashSet::new();
                root.core
                    .values()
                    .for_each(|value| add_claimable(value, &mut keys));
                keys
            })
            .contains(&in_file(node, key(node)))
    }
}

impl Pass<'_> {
    /// Puts the claim of `core` on the chain.
    pub(super) fn enter(&mut self, core: Node, claim: HostClaim) -> Result<(), Halt> {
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
    ) -> Result<Option<Node>, Halt> {
        self.chain.links.truncate(at + 1);
        let link = self.chain.links.pop();
        match (read, link) {
            (Err(Halt::Failed(failed, reason)), Some(link)) if failed == at => {
                self.entries.truncate(link.entries);
                self.used.truncate(link.claim.used);
                self.fail_result(&link.claim.extension, reason);
                self.chain
                    .failed
                    .entry(body(&link.claim.source).to_owned())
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

fn body(source: &Value) -> &str {
    source.get("body").and_then(Value::as_str).unwrap_or("")
}

/// Whether two claims have the same record (C2-X-024) and equal nodes
/// (C2-A-161), not from two files.
fn same_claim(a_source: &Value, a: &Node, b_source: &Value, b: &Node) -> bool {
    a_source == b_source
        && (!a.contains_key("pos") || !b.contains_key("pos") || file(a) == file(b))
        && trees_equal(&Value::Object(a.clone()), &Value::Object(b.clone()))
        // `trees_equal` takes a decorative image for one with an empty `alt`.
        && key(a) == key(b)
}

fn file(node: &Node) -> Option<&Value> {
    node.get("pos").and_then(|pos| pos.get("file"))
}

fn add_claimable(value: &Value, keys: &mut HashSet<String>) {
    match value {
        Value::Array(items) => items.iter().for_each(|item| add_claimable(item, keys)),
        Value::Object(map) => {
            if matches!(
                map.get("type").and_then(Value::as_str),
                Some("code_block" | "div" | "inline_extension" | "leaf_extension")
            ) {
                let key = key(map);
                keys.insert(in_file(map, key.clone()));
                keys.insert(key);
            }
            map.values().for_each(|value| add_claimable(value, keys));
        }
        _ => {}
    }
}

/// As in `same_claim`, a node with a position stands for those of its file only.
fn in_file(node: &Node, key: String) -> String {
    match node.get("pos") {
        Some(pos) => format!("{}@{key}", pos.get("file").unwrap_or(&Value::Null)),
        None => key,
    }
}

/// The JSON of a node without source geometry and resolved fields
/// (C2-A-162), adjacent texts as one (C2-A-040).
fn key(node: &Node) -> String {
    fn joined(items: impl Iterator<Item = Value>) -> Value {
        let mut out: Vec<Value> = Vec::new();
        for item in items {
            if let (Some(last), Some(next)) = (out.last().and_then(text), text(&item)) {
                let value = format!("{last}{next}");
                out.pop();
                out.push(json!({"type": "text", "value": value}));
            } else {
                out.push(item);
            }
        }
        Value::Array(out)
    }
    fn text(node: &Value) -> Option<&str> {
        let map = node.as_object().filter(|map| map.len() == 2)?;
        (map.get("type")? == "text").then(|| map.get("value")?.as_str())?
    }
    fn bare(value: &Value, span_marks: bool) -> Value {
        match value {
            Value::Array(items) => joined(items.iter().map(|item| bare(item, span_marks))),
            Value::Object(map) => {
                let view = V::from(value);
                let fields = result_fields(view);
                let span_marks = if kind(view) == NodeKind::Table {
                    list_has_span_marks(view)
                } else {
                    span_marks
                };
                map.iter()
                    .filter(|(name, _)| !skipped_in(view, fields, name, span_marks))
                    .map(|(name, value)| (name.clone(), bare(value, span_marks)))
                    .collect()
            }
            other => other.clone(),
        }
    }
    bare(&Value::Object(node.clone()), false).to_string()
}
