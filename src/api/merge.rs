//! Three-way merge of resolved 2.0 trees (C2-T-063 and C2-T-064).

use super::{Error, Tree, TreeReadOptions, Value};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};

mod matcher;
use matcher::{
    ambiguous_duplicates, cross_gap_collision, displaced_gaps, duplicate_identity, insertion_gaps,
    mapping, monotone, moved_members, sequence,
};

/// A structural reason that prevents a safe automatic merge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum MergeConflictReason {
    /// Two sides changed one indivisible field differently.
    BothChanged,
    /// One side deleted a node changed or moved by the other.
    DeleteEdit,
    /// Sibling matching or ordering is ambiguous.
    ConcurrentSequenceEdit,
    /// One identity was reused for incompatible nodes.
    IdentityCollision,
    /// Independent edits together produce an invalid tree.
    ResultInvalid,
}

/// A conflict path is relative to the base tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct MergeConflict {
    /// RFC 6901 pointer into the base tree.
    pub path: String,
    /// Why the merge cannot choose a tree.
    pub reason: MergeConflictReason,
    /// Identity of the base node, where it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_node_id: Option<String>,
    /// Pointer into our tree, where the node survives.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ours_path: Option<String>,
    /// Pointer into their tree, where the node survives.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theirs_path: Option<String>,
}

/// A result with either one valid tree or one or more typed conflicts.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum MergeResult {
    /// No conflict; the tree has no source positions.
    Merged(Box<Tree>),
    /// No partial tree is available.
    Conflicted(Vec<MergeConflict>),
}

impl MergeResult {
    /// The merged tree, when the operation succeeded.
    #[must_use]
    pub fn tree(&self) -> Option<&Tree> {
        match self {
            Self::Merged(tree) => Some(tree),
            Self::Conflicted(_) => None,
        }
    }

    /// The ordered conflict list, empty for a successful merge.
    #[must_use]
    pub fn conflicts(&self) -> &[MergeConflict] {
        match self {
            Self::Merged(_) => &[],
            Self::Conflicted(conflicts) => conflicts,
        }
    }
}

/// `mergeTree`: merges two revisions of a common tree (C2-T-044); `read`
/// carries the extension declarations of the three inputs and the result.
///
/// # Errors
///
/// A refused input tree returns `CarveTreeError`; an internally inconsistent
/// state returns `CarveMergeError`.
pub fn merge_tree(
    base: &Tree,
    ours: &Tree,
    theirs: &Tree,
    read: &TreeReadOptions<'_>,
) -> Result<MergeResult, Error> {
    merge_with_policy(base, ours, theirs, read, false)
}

// Git compares structural line anchors after folding prose. Character-level
// splicing across a changed break can apply the same insertion twice.
#[cfg(feature = "fs")]
pub(crate) fn git_merge(base: &Tree, ours: &Tree, theirs: &Tree) -> Result<MergeResult, Error> {
    merge_with_policy(base, ours, theirs, &TreeReadOptions::default(), true)
}

fn merge_with_policy(
    base: &Tree,
    ours: &Tree,
    theirs: &Tree,
    read: &TreeReadOptions<'_>,
    structural: bool,
) -> Result<MergeResult, Error> {
    for tree in [base, ours, theirs] {
        super::validate_tree(tree, read)?;
    }
    let (base, ours, theirs) = (semantic(base)?, semantic(ours)?, semantic(theirs)?);
    let mut merger = Merger {
        structural,
        ..Merger::default()
    };
    let result = merger.value(Some(&base), Some(&ours), Some(&theirs), "");
    if !merger.conflicts.is_empty() {
        for conflict in &mut merger.conflicts {
            conflict.ours_path = surviving_node_path(&base, &ours, &conflict.path);
            conflict.theirs_path = surviving_node_path(&base, &theirs, &conflict.path);
        }
        return Ok(MergeResult::Conflicted(merger.conflicts));
    }
    let mut result = result.ok_or_else(|| Error::Merge {
        reason: super::MergeErrorReason::InconsistentState,
        message: "the merge removed the root".into(),
    })?;
    if duplicate_identity(&mut result) {
        return Ok(MergeResult::Conflicted(vec![MergeConflict {
            path: String::new(),
            reason: MergeConflictReason::IdentityCollision,
            base_node_id: None,
            ours_path: Some(String::new()),
            theirs_path: Some(String::new()),
        }]));
    }
    match super::decode_tree(&result.to_string(), read) {
        Ok(tree) => Ok(MergeResult::Merged(Box::new(tree))),
        Err(Error::Tree(reason)) => Ok(MergeResult::Conflicted(vec![MergeConflict {
            path: tree_error_path(&reason),
            reason: MergeConflictReason::ResultInvalid,
            base_node_id: None,
            ours_path: None,
            theirs_path: None,
        }])),
        Err(error) => Err(error),
    }
}

fn tree_error_path(error: &crate::reader::TreeError) -> String {
    error.path.clone()
}

#[cfg(feature = "fs")]
pub(crate) fn git_document(tree: &Tree) -> Result<Tree, Error> {
    super::decode_tree(&semantic(tree)?.to_string(), &TreeReadOptions::default())
}

fn semantic(tree: &Tree) -> Result<Value, Error> {
    let mut value = tree.value()?;
    walk_nodes(&mut value, |map| {
        map.remove("pos");
        map.remove("segments");
        map.remove("srcByteLength");
        strip_results(map);
    });
    Ok(value)
}

// Node-bearing slots are generated from the AST schema's child visitors.
// Free extension JSON is deliberately outside this walk.
const NODE_SLOTS: &[&str] = &[
    "annotation",
    "base",
    "caption",
    "children",
    "columns",
    "fallback",
    "longDescription",
    "pairs",
    "prefix",
    "short",
    "suffix",
    "title",
];

fn walk_nodes(root: &mut Value, mut visit: impl FnMut(&mut serde_json::Map<String, Value>)) {
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        let Some(map) = node.as_object_mut() else {
            continue;
        };
        visit(map);
        for (key, slot) in map.iter_mut() {
            if key == "metadata" {
                pending.extend(metadata_nodes(slot));
                continue;
            }
            if key == "slots" {
                if let Value::Object(slots) = slot {
                    for children in slots.values_mut().filter_map(Value::as_array_mut) {
                        pending.extend(children.iter_mut());
                    }
                }
                continue;
            }
            if !NODE_SLOTS.contains(&key.as_str()) {
                continue;
            }
            match slot {
                Value::Object(_) => pending.push(slot),
                Value::Array(children) => pending.extend(children.iter_mut()),
                _ => {}
            }
        }
    }
}

fn metadata_nodes(root: &mut Value) -> Vec<&mut Value> {
    let Some(fields) = root.as_object_mut() else {
        return Vec::new();
    };
    let mut pending: Vec<_> = fields
        .iter_mut()
        .filter(|(key, _)| {
            matches!(
                key.as_str(),
                "title" | "subtitle" | "abstract" | "headers" | "footers" | "fields"
            )
        })
        .map(|(_, value)| value)
        .collect();
    let mut nodes = Vec::new();
    while let Some(value) = pending.pop() {
        if value.get("type").and_then(Value::as_str).is_some() {
            nodes.push(value);
            continue;
        }
        match value {
            Value::Object(map) => pending.extend(map.values_mut()),
            Value::Array(items) => pending.extend(items.iter_mut()),
            _ => {}
        }
    }
    nodes
}

fn strip_results(map: &mut serde_json::Map<String, Value>) {
    let node = map.get("type").and_then(Value::as_str).map(str::to_owned);
    let fields: &[&str] = match node.as_deref() {
        Some("abbreviation") => &["expansion"],
        Some("caption_number") => &["n"],
        Some("citation") => &["number", "useIndex"],
        Some("document") => &["stages"],
        Some("footnote_ref" | "inline_footnote" | "math") => &["number"],
        Some("heading") => &["generatedId"],
        Some("include") => &["children", "file"],
        Some("table_column") => &["resolvedAlign", "resolvedValign"],
        Some("xref") => &["href"],
        _ => &[],
    };
    for field in fields {
        map.remove(*field);
    }
    if matches!(node.as_deref(), Some("link" | "image")) && map.contains_key("key") {
        map.remove("href");
        map.remove("src");
        map.remove("tooltip");
    }
    if node.as_deref() == Some("table_cell") && map.contains_key("span") {
        map.remove("colspan");
        map.remove("rowspan");
    }
}

pub(super) fn same_readback(a: &Tree, b: &Tree) -> Result<bool, Error> {
    let mut a = semantic(a)?;
    let mut b = semantic(b)?;
    strip_identity(&mut a);
    strip_identity(&mut b);
    Ok(a == b)
}

fn strip_identity(root: &mut Value) {
    walk_nodes(root, |map| {
        map.remove("id");
    });
}

fn identity(value: &Value) -> Option<&str> {
    value.get("id")?.as_str()
}

fn pointer(path: &str, field: &str) -> String {
    format!("{path}/{}", field.replace('~', "~0").replace('/', "~1"))
}

fn surviving_node_path(base: &Value, side: &Value, base_path: &str) -> Option<String> {
    let (mut original, mut revision) = (base, side);
    let mut revision_path = String::new();
    let mut node_path = String::new();
    let mut wrapper = false;
    for token in base_path.split('/').skip(1) {
        match (original, revision) {
            (Value::Object(before), Value::Object(after)) => {
                let key = token.replace("~1", "/").replace("~0", "~");
                let next = after.get(&key)?;
                if !(NODE_SLOTS.contains(&key.as_str())
                    || matches!(key.as_str(), "slots" | "metadata")
                    || wrapper)
                    || !before.contains_key(&key)
                {
                    return Some(node_path);
                }
                original = before.get(&key)?;
                revision = next;
                revision_path = pointer(&revision_path, &key);
                wrapper |= matches!(key.as_str(), "slots" | "metadata");
            }
            (Value::Array(before), Value::Array(after)) => {
                let index = token.parse::<usize>().ok()?;
                let matched = mapping(before, after).map.get(index).copied().flatten()?;
                original = before.get(index)?;
                revision = after.get(matched)?;
                revision_path = format!("{revision_path}/{matched}");
            }
            _ => return None,
        }
        if revision.get("type").is_some() {
            node_path.clone_from(&revision_path);
            wrapper = false;
        }
    }
    Some(node_path)
}

#[derive(Default)]
struct Merger {
    structural: bool,
    conflicts: Vec<MergeConflict>,
}

impl Merger {
    fn conflict(&mut self, path: &str, reason: MergeConflictReason, base: Option<&Value>) {
        self.conflicts.push(MergeConflict {
            path: path.into(),
            reason,
            base_node_id: base.and_then(identity).map(str::to_owned),
            ours_path: None,
            theirs_path: None,
        });
    }

    fn value(
        &mut self,
        base: Option<&Value>,
        ours: Option<&Value>,
        theirs: Option<&Value>,
        path: &str,
    ) -> Option<Value> {
        if ours == theirs {
            return ours.cloned();
        }
        if ours == base {
            return theirs.cloned();
        }
        if theirs == base {
            return ours.cloned();
        }
        let (Some(base), Some(ours), Some(theirs)) = (base, ours, theirs) else {
            let reason = if base.is_none() {
                MergeConflictReason::BothChanged
            } else {
                MergeConflictReason::DeleteEdit
            };
            self.conflict(path, reason, base);
            return None;
        };
        match (base, ours, theirs) {
            (Value::Object(b), Value::Object(o), Value::Object(t))
                if b.get("type") == o.get("type") && b.get("type") == t.get("type") =>
            {
                Some(self.object(b, o, t, path))
            }
            (Value::Array(b), Value::Array(o), Value::Array(t)) => Some(self.array(b, o, t, path)),
            _ => {
                self.conflict(path, MergeConflictReason::BothChanged, Some(base));
                None
            }
        }
    }

    fn object(
        &mut self,
        base: &serde_json::Map<String, Value>,
        ours: &serde_json::Map<String, Value>,
        theirs: &serde_json::Map<String, Value>,
        path: &str,
    ) -> Value {
        let keys: BTreeSet<_> = base
            .keys()
            .chain(ours.keys())
            .chain(theirs.keys())
            .collect();
        let mut merged = serde_json::Map::new();
        for key in keys {
            if let Some(value) = self.value(
                base.get(key),
                ours.get(key),
                theirs.get(key),
                &pointer(path, key),
            ) {
                merged.insert(key.clone(), value);
            }
        }
        Value::Object(merged)
    }

    fn array(&mut self, base: &[Value], ours: &[Value], theirs: &[Value], path: &str) -> Value {
        if !self.structural
            && (base.len() != ours.len() || base.len() != theirs.len())
            && let (Some(base), Some(ours), Some(theirs)) =
                (plain_inline(base), plain_inline(ours), plain_inline(theirs))
        {
            if let Some(merged) = merge_inline_text(&base, &ours, &theirs) {
                return inline_nodes(&merged);
            }
            self.conflict(path, MergeConflictReason::ConcurrentSequenceEdit, None);
            return Value::Array(Vec::new());
        }
        let plan = SequencePlan::new(base, ours, theirs);
        if let Some((gaps, reason)) = plan.conflict(self.structural) {
            for gap in gaps {
                let at = gap.map_or_else(|| path.to_string(), |gap| format!("{path}/{gap}"));
                let base_node = if reason == MergeConflictReason::DeleteEdit {
                    gap.and_then(|index| base.get(index))
                } else {
                    None
                };
                self.conflict(&at, reason, base_node);
            }
            return Value::Array(Vec::new());
        }
        Value::Array(plan.merge(self, path))
    }
}

struct SequencePlan<'a> {
    base: &'a [Value],
    ours: &'a [Value],
    theirs: &'a [Value],
    ours_map: Vec<Option<usize>>,
    theirs_map: Vec<Option<usize>>,
    ours_gaps: Vec<Vec<Value>>,
    theirs_gaps: Vec<Vec<Value>>,
    ours_moved: Vec<bool>,
    theirs_moved: Vec<bool>,
    order: Vec<usize>,
    incompatible_moves: bool,
    ambiguous_match: Option<usize>,
}

impl<'a> SequencePlan<'a> {
    fn new(base: &'a [Value], ours: &'a [Value], theirs: &'a [Value]) -> Self {
        let ours_matching = mapping(base, ours);
        let theirs_matching = mapping(base, theirs);
        let ambiguous_match = ours_matching.ambiguous_at.or(theirs_matching.ambiguous_at);
        let ours_map = ours_matching.map;
        let theirs_map = theirs_matching.map;
        let ours_gaps = insertion_gaps(ours, &ours_map, base.len());
        let theirs_gaps = insertion_gaps(theirs, &theirs_map, base.len());
        let ours_order = sequence(&ours_map, ours.len());
        let theirs_order = sequence(&theirs_map, theirs.len());
        let ours_moved = moved_members(&ours_order, base.len());
        let theirs_moved = moved_members(&theirs_order, base.len());
        let ours_reordered = !monotone(&ours_order);
        let theirs_reordered = !monotone(&theirs_order);
        let incompatible_moves = ours_reordered && theirs_reordered && ours_order != theirs_order;
        let order = if ours_reordered {
            ours_order
        } else if theirs_reordered {
            theirs_order
        } else {
            (0..base.len()).collect()
        };
        Self {
            base,
            ours,
            theirs,
            ours_map,
            theirs_map,
            ours_gaps,
            theirs_gaps,
            ours_moved,
            theirs_moved,
            order,
            incompatible_moves,
            ambiguous_match,
        }
    }

    fn conflict(&self, structural: bool) -> Option<(Vec<Option<usize>>, MergeConflictReason)> {
        if ambiguous_duplicates([self.base, self.ours, self.theirs]) {
            return Some((vec![None], MergeConflictReason::ConcurrentSequenceEdit));
        }
        // An unmatched run can still contain an identifiable deletion of an
        // edited line. Git reports that base pointer before the broader gap.
        if structural && let Some(index) = self.deleted_changed_index() {
            return Some((vec![Some(index)], MergeConflictReason::DeleteEdit));
        }
        if let Some(index) = self.ambiguous_match {
            return Some((
                vec![Some(index)],
                MergeConflictReason::ConcurrentSequenceEdit,
            ));
        }
        if let Some(gap) = self.unconsumed_gap() {
            return Some((vec![Some(gap)], MergeConflictReason::ConcurrentSequenceEdit));
        }
        if let Some(index) = self.ambiguous_deleted_span() {
            return Some((
                vec![Some(index)],
                MergeConflictReason::ConcurrentSequenceEdit,
            ));
        }
        if let Some(index) = self.deleted_edit_with_insertion() {
            return Some((
                vec![Some(index)],
                MergeConflictReason::ConcurrentSequenceEdit,
            ));
        }
        if self.incompatible_moves {
            return Some((vec![None], MergeConflictReason::ConcurrentSequenceEdit));
        }
        let displaced = displaced_gaps(
            (&self.ours_map, self.ours.len()),
            (&self.theirs_map, self.theirs.len()),
        );
        if !displaced.is_empty() {
            return Some((displaced, MergeConflictReason::ConcurrentSequenceEdit));
        }
        if let Some(index) = self.deleted_changed_index() {
            return Some((vec![Some(index)], MergeConflictReason::DeleteEdit));
        }
        cross_gap_collision(&self.ours_gaps, &self.theirs_gaps)
            .map(|gap| (vec![Some(gap)], MergeConflictReason::IdentityCollision))
    }

    fn unconsumed_gap(&self) -> Option<usize> {
        let visited: BTreeSet<_> = self.order.iter().copied().collect();
        (1..=self.base.len()).find(|&gap| {
            !visited.contains(&(gap - 1))
                && (self
                    .ours_gaps
                    .get(gap)
                    .is_some_and(|items| !items.is_empty())
                    || self
                        .theirs_gaps
                        .get(gap)
                        .is_some_and(|items| !items.is_empty()))
        })
    }

    fn ambiguous_deleted_span(&self) -> Option<usize> {
        (0..self.base.len()).find(|&index| {
            if self.ours_map.get(index) != Some(&None) || self.theirs_map.get(index) != Some(&None)
            {
                return false;
            }
            [index, index + 1].into_iter().any(|gap| {
                self.ours_gaps
                    .get(gap)
                    .is_some_and(|items| !items.is_empty())
                    || self
                        .theirs_gaps
                        .get(gap)
                        .is_some_and(|items| !items.is_empty())
            })
        })
    }

    fn deleted_edit_with_insertion(&self) -> Option<usize> {
        (0..self.base.len()).find(|&index| {
            let ours = self.ours_map.get(index).copied().flatten();
            let theirs = self.theirs_map.get(index).copied().flatten();
            let side = match (ours, theirs) {
                (None, Some(at)) if self.theirs.get(at) != self.base.get(index) => {
                    Some(&self.theirs_gaps)
                }
                (Some(at), None) if self.ours.get(at) != self.base.get(index) => {
                    Some(&self.ours_gaps)
                }
                _ => None,
            };
            side.is_some_and(|gaps| {
                [index, index + 1]
                    .into_iter()
                    .any(|gap| gaps.get(gap).is_some_and(|items| !items.is_empty()))
            })
        })
    }

    fn deleted_changed_index(&self) -> Option<usize> {
        (0..self.base.len()).find(|&index| {
            let ours = self.ours_map.get(index).copied().flatten();
            let theirs = self.theirs_map.get(index).copied().flatten();
            match (ours, theirs) {
                (None, Some(at)) => {
                    self.theirs.get(at) != self.base.get(index)
                        || self.theirs_moved.get(index) == Some(&true)
                }
                (Some(at), None) => {
                    self.ours.get(at) != self.base.get(index)
                        || self.ours_moved.get(index) == Some(&true)
                }
                _ => false,
            }
        })
    }

    fn merge(&self, merger: &mut Merger, path: &str) -> Vec<Value> {
        let mut result = Vec::new();
        self.add_gap(&mut result, 0, merger, path);
        for &index in &self.order {
            let oi = self.ours_map.get(index).copied().flatten();
            let ti = self.theirs_map.get(index).copied().flatten();
            let at = format!("{path}/{index}");
            if (oi.is_none() && self.theirs_moved.get(index) == Some(&true))
                || (ti.is_none() && self.ours_moved.get(index) == Some(&true))
            {
                merger.conflict(&at, MergeConflictReason::DeleteEdit, self.base.get(index));
                continue;
            }
            if let Some(value) = merger.value(
                self.base.get(index),
                oi.and_then(|n| self.ours.get(n)),
                ti.and_then(|n| self.theirs.get(n)),
                &at,
            ) {
                result.push(value);
            }
            self.add_gap(&mut result, index + 1, merger, path);
        }
        result
    }

    fn add_gap(&self, result: &mut Vec<Value>, gap: usize, merger: &mut Merger, path: &str) {
        let ours: &[Value] = self.ours_gaps.get(gap).map_or(&[], Vec::as_slice);
        let theirs: &[Value] = self.theirs_gaps.get(gap).map_or(&[], Vec::as_slice);
        if ours == theirs {
            result.extend_from_slice(ours);
            return;
        }
        let theirs_by_id: HashMap<_, _> = theirs
            .iter()
            .enumerate()
            .filter_map(|(at, item)| identity(item).map(|id| (id, at)))
            .collect();
        let mut shared = Vec::new();
        for (at, item) in ours.iter().enumerate() {
            let Some(other_at) = identity(item).and_then(|id| theirs_by_id.get(id)).copied() else {
                continue;
            };
            if theirs.get(other_at) != Some(item) {
                merger.conflict(
                    &format!("{path}/{gap}"),
                    MergeConflictReason::IdentityCollision,
                    self.base.get(gap),
                );
                return;
            }
            shared.push((at, other_at, item));
        }
        if !shared.windows(2).all(|pair| {
            pair.first()
                .zip(pair.get(1))
                .is_some_and(|(a, b)| a.1 < b.1)
        }) {
            merger.conflict(
                &format!("{path}/{gap}"),
                MergeConflictReason::ConcurrentSequenceEdit,
                self.base.get(gap),
            );
            return;
        }
        let (mut our_start, mut their_start) = (0, 0);
        for (our_at, their_at, item) in shared {
            result.extend(ours.iter().take(our_at).skip(our_start).cloned());
            result.extend(theirs.iter().take(their_at).skip(their_start).cloned());
            result.push(item.clone());
            our_start = our_at + 1;
            their_start = their_at + 1;
        }
        result.extend(ours.iter().skip(our_start).cloned());
        result.extend(theirs.iter().skip(their_start).cloned());
    }
}

fn plain_inline(nodes: &[Value]) -> Option<String> {
    let mut text = String::new();
    for node in nodes {
        let fields = node.as_object()?;
        match fields.get("type")?.as_str()? {
            "text" if fields.len() == 2 => text.push_str(fields.get("value")?.as_str()?),
            "soft_break" if fields.len() == 1 => text.push('\n'),
            _ => return None,
        }
    }
    Some(text)
}

struct TextChange {
    start: usize,
    end: usize,
    replacement: Vec<char>,
}

fn text_change(base: &[char], side: &[char]) -> TextChange {
    let start = base.iter().zip(side).take_while(|(a, b)| a == b).count();
    let tail = base
        .get(start..)
        .unwrap_or_default()
        .iter()
        .rev()
        .zip(side.get(start..).unwrap_or_default().iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    TextChange {
        start,
        end: base.len() - tail,
        replacement: side
            .get(start..side.len() - tail)
            .unwrap_or_default()
            .to_vec(),
    }
}

fn merge_inline_text(base: &str, ours: &str, theirs: &str) -> Option<String> {
    let base: Vec<_> = base.chars().collect();
    let ours: Vec<_> = ours.chars().collect();
    let theirs: Vec<_> = theirs.chars().collect();
    let first = text_change(&base, &ours);
    let second = text_change(&base, &theirs);
    let mut merged = base;
    if first.start == second.start
        && first.end == second.end
        && first.replacement == second.replacement
    {
        merged.splice(first.start..first.end, first.replacement);
    } else if first.start == first.end && second.start == second.end && first.start == second.start
    {
        merged.splice(
            first.start..first.end,
            first.replacement.into_iter().chain(second.replacement),
        );
    } else if first.end <= second.start {
        merged.splice(second.start..second.end, second.replacement);
        merged.splice(first.start..first.end, first.replacement);
    } else if second.end <= first.start {
        merged.splice(first.start..first.end, first.replacement);
        merged.splice(second.start..second.end, second.replacement);
    } else {
        return None;
    }
    Some(merged.into_iter().collect())
}

fn inline_nodes(text: &str) -> Value {
    let mut nodes = Vec::new();
    for (index, part) in text.split('\n').enumerate() {
        if index > 0 {
            nodes.push(serde_json::json!({"type":"soft_break"}));
        }
        if !part.is_empty() {
            nodes.push(serde_json::json!({"type":"text", "value":part}));
        }
    }
    Value::Array(nodes)
}

#[cfg(test)]
mod tests;
