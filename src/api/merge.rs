//! Three-way merge of resolved 2.0 trees (C2-T-063 and C2-T-064).

use super::{Error, Tree, TreeReadOptions, Value};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};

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

/// Merges three valid trees with default tree reader settings.
///
/// # Errors
///
/// A refused input tree returns `CarveTreeError`; an internally inconsistent
/// state returns `CarveMergeError`.
pub fn merge_tree(base: &Tree, ours: &Tree, theirs: &Tree) -> Result<MergeResult, Error> {
    merge_tree_with(base, ours, theirs, TreeReadOptions::default())
}

/// Merges three valid trees with extension declarations.
///
/// # Errors
///
/// As [`merge_tree`].
pub fn merge_tree_with(
    base: &Tree,
    ours: &Tree,
    theirs: &Tree,
    read: TreeReadOptions<'_>,
) -> Result<MergeResult, Error> {
    for tree in [base, ours, theirs] {
        super::validate_tree_with(tree, read)?;
    }
    let (base, ours, theirs) = (semantic(base)?, semantic(ours)?, semantic(theirs)?);
    let mut merger = Merger::default();
    let result = merger.value(Some(&base), Some(&ours), Some(&theirs), "");
    if !merger.conflicts.is_empty() {
        return Ok(MergeResult::Conflicted(merger.conflicts));
    }
    let result = result.ok_or_else(|| Error::Merge {
        reason: "empty-root".into(),
    })?;
    match super::decode_tree_with(&result.to_string(), read) {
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
    match error {
        crate::reader::TreeError::Json(_) => String::new(),
        crate::reader::TreeError::Schema { path, .. }
        | crate::reader::TreeError::Reader { path, .. }
        | crate::reader::TreeError::Decode { path, .. } => path.clone(),
    }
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
        if map.get("type").and_then(Value::as_str) == Some("document")
            && let Some(extensions) = map.get_mut("extensions").and_then(Value::as_array_mut)
        {
            extensions.retain(|declaration| {
                declaration.get("name").and_then(Value::as_str) != Some("carve.identity")
            });
            if extensions.is_empty() {
                map.remove("extensions");
            }
        }
        if let Some(data) = map.get_mut("data").and_then(Value::as_object_mut) {
            data.remove("carve.identity");
            if data.is_empty() {
                map.remove("data");
            }
        }
    });
}

fn identity(value: &Value) -> Option<&str> {
    value
        .get("data")?
        .get("carve.identity")?
        .get("id")?
        .as_str()
}

fn pointer(path: &str, field: &str) -> String {
    format!("{path}/{}", field.replace('~', "~0").replace('/', "~1"))
}

#[derive(Default)]
struct Merger {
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
        if (base.len() != ours.len() || base.len() != theirs.len())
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
        if let Some((gap, reason)) = plan.conflict() {
            let at = gap.map_or_else(|| path.to_string(), |gap| format!("{path}/{gap}"));
            let base_node = if reason == MergeConflictReason::DeleteEdit {
                gap.and_then(|index| base.get(index))
            } else {
                None
            };
            self.conflict(&at, reason, base_node);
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
}

impl<'a> SequencePlan<'a> {
    fn new(base: &'a [Value], ours: &'a [Value], theirs: &'a [Value]) -> Self {
        let ours_map = mapping(base, ours);
        let theirs_map = mapping(base, theirs);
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
        }
    }

    fn conflict(&self) -> Option<(Option<usize>, MergeConflictReason)> {
        if let Some(gap) = self.unconsumed_gap() {
            return Some((Some(gap), MergeConflictReason::ConcurrentSequenceEdit));
        }
        if let Some(index) = self.ambiguous_deleted_span() {
            return Some((Some(index), MergeConflictReason::ConcurrentSequenceEdit));
        }
        if ambiguous_duplicates(
            self.base,
            self.ours,
            self.theirs,
            &self.ours_map,
            &self.theirs_map,
        ) || self.incompatible_moves
        {
            return Some((None, MergeConflictReason::ConcurrentSequenceEdit));
        }
        if let Some(index) = self.deleted_changed_index() {
            return Some((Some(index), MergeConflictReason::DeleteEdit));
        }
        cross_gap_collision(&self.ours_gaps, &self.theirs_gaps)
            .map(|gap| (Some(gap), MergeConflictReason::IdentityCollision))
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
        for item in ours {
            if let Some(id) = identity(item)
                && theirs.iter().any(|other| identity(other) == Some(id))
            {
                merger.conflict(
                    &format!("{path}/{gap}"),
                    MergeConflictReason::IdentityCollision,
                    self.base.get(gap),
                );
            }
        }
        result.extend_from_slice(ours);
        result.extend_from_slice(theirs);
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

fn monotone(order: &[usize]) -> bool {
    order.windows(2).all(|pair| pair.first() < pair.get(1))
}

fn moved_members(order: &[usize], base_len: usize) -> Vec<bool> {
    let mut moved = vec![false; base_len];
    let mut largest = None;
    for &index in order {
        if largest.is_some_and(|previous| index < previous)
            && let Some(slot) = moved.get_mut(index)
        {
            *slot = true;
        }
        largest = Some(largest.map_or(index, |previous: usize| previous.max(index)));
    }
    let mut smallest = None;
    for &index in order.iter().rev() {
        if smallest.is_some_and(|following| index > following)
            && let Some(slot) = moved.get_mut(index)
        {
            *slot = true;
        }
        smallest = Some(smallest.map_or(index, |following: usize| following.min(index)));
    }
    moved
}

fn sequence(map: &[Option<usize>], len: usize) -> Vec<usize> {
    let mut order = vec![None; len];
    for (base, side) in map.iter().enumerate() {
        if let Some(side) = side
            && let Some(slot) = order.get_mut(*side)
        {
            *slot = Some(base);
        }
    }
    order.into_iter().flatten().collect()
}

fn mapping(base: &[Value], side: &[Value]) -> Vec<Option<usize>> {
    let mut matcher = Matcher {
        matched: vec![None; base.len()],
        used: vec![false; side.len()],
    };
    let by_id: HashMap<_, _> = side
        .iter()
        .enumerate()
        .filter_map(|(at, node)| identity(node).map(|id| (id, at)))
        .collect();
    let mut exact = HashMap::<String, (usize, usize)>::new();
    for (at, node) in side.iter().enumerate() {
        let key = node.to_string();
        let entry = exact.entry(key).or_insert((at, 0));
        entry.1 += 1;
    }
    for (at, node) in base.iter().enumerate() {
        if let Some(&next) = identity(node).and_then(|id| by_id.get(id)) {
            matcher.pair(at, next);
        }
    }
    for (at, node) in base.iter().enumerate() {
        if matcher.matched.get(at).is_some_and(Option::is_some) {
            continue;
        }
        if let Some(&(next, 1)) = exact.get(&node.to_string()) {
            matcher.pair(at, next);
        }
    }
    matcher.match_unmatched_segments();
    matcher.matched
}

struct Matcher {
    matched: Vec<Option<usize>>,
    used: Vec<bool>,
}

impl Matcher {
    fn pair(&mut self, base: usize, side: usize) {
        if let (Some(slot), Some(occupied)) = (self.matched.get_mut(base), self.used.get_mut(side))
            && slot.is_none()
            && !*occupied
        {
            *slot = Some(side);
            *occupied = true;
        }
    }

    fn match_unmatched_segments(&mut self) {
        let anchors: Vec<_> = self
            .matched
            .iter()
            .enumerate()
            .filter_map(|(base, side)| side.map(|side| (base, side)))
            .collect();
        if !monotone(&anchors.iter().map(|(_, side)| *side).collect::<Vec<_>>()) {
            return;
        }
        let (mut base_start, mut side_start) = (0, 0);
        for (base_end, side_end) in anchors
            .into_iter()
            .chain([(self.matched.len(), self.used.len())])
        {
            if base_end >= base_start
                && side_end >= side_start
                && base_end - base_start == side_end - side_start
            {
                for offset in 0..base_end - base_start {
                    self.pair(base_start + offset, side_start + offset);
                }
            }
            base_start = base_end + 1;
            side_start = side_end + 1;
        }
    }
}

fn ambiguous_duplicates(
    base: &[Value],
    ours: &[Value],
    theirs: &[Value],
    ours_map: &[Option<usize>],
    theirs_map: &[Option<usize>],
) -> bool {
    if base == ours || base == theirs {
        return false;
    }
    let mut groups = HashMap::<String, Vec<usize>>::new();
    for (index, node) in base.iter().enumerate() {
        if identity(node).is_none() {
            groups.entry(node.to_string()).or_default().push(index);
        }
    }
    groups.values().any(|indices| {
        indices.len() > 1
            && indices.iter().any(|&index| {
                let expected = base.get(index);
                let ours = ours_map
                    .get(index)
                    .copied()
                    .flatten()
                    .and_then(|at| ours.get(at));
                let theirs = theirs_map
                    .get(index)
                    .copied()
                    .flatten()
                    .and_then(|at| theirs.get(at));
                ours != expected || theirs != expected
            })
    })
}

fn cross_gap_collision(ours: &[Vec<Value>], theirs: &[Vec<Value>]) -> Option<usize> {
    let mut by_id = HashMap::<&str, (usize, &Value)>::new();
    for (gap, nodes) in ours.iter().enumerate() {
        for node in nodes {
            if let Some(id) = identity(node) {
                by_id.insert(id, (gap, node));
            }
        }
    }
    for (gap, nodes) in theirs.iter().enumerate() {
        for node in nodes {
            if let Some((our_gap, ours)) = identity(node).and_then(|id| by_id.get(id))
                && (*our_gap != gap || *ours != node)
            {
                return Some(*our_gap);
            }
        }
    }
    None
}

fn insertion_gaps(side: &[Value], map: &[Option<usize>], base_len: usize) -> Vec<Vec<Value>> {
    let mut out = vec![Vec::new(); base_len + 1];
    let mut reverse = vec![None; side.len()];
    for (base, at) in map.iter().enumerate() {
        if let Some(at) = at
            && let Some(slot) = reverse.get_mut(*at)
        {
            *slot = Some(base);
        }
    }
    let mut current_gap = 0;
    for (at, node) in side.iter().enumerate() {
        if let Some(base) = reverse.get(at).copied().flatten() {
            current_gap = base + 1;
        } else if let Some(gap) = out.get_mut(current_gap) {
            gap.push(node.clone());
        }
    }
    out
}
