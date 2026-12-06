//! Three-way merge of resolved 2.0 trees (C2-T-063 and C2-T-064).

use super::{Error, Tree, TreeReadOptions, Value};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap, HashSet};

/// A structural reason that prevents a safe automatic merge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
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
    let mut pending = vec![&mut value];
    while let Some(item) = pending.pop() {
        match item {
            Value::Object(map) => {
                map.remove("pos");
                map.remove("segments");
                map.remove("srcByteLength");
                strip_results(map);
                pending.extend(map.values_mut());
            }
            Value::Array(items) => pending.extend(items.iter_mut()),
            _ => {}
        }
    }
    Ok(value)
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
    let mut pending = vec![root];
    while let Some(item) = pending.pop() {
        match item {
            Value::Object(map) => {
                if map.get("type").and_then(Value::as_str) == Some("document")
                    && let Some(extensions) =
                        map.get_mut("extensions").and_then(Value::as_array_mut)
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
                pending.extend(map.values_mut());
            }
            Value::Array(items) => pending.extend(items.iter_mut()),
            _ => {}
        }
    }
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
            self.conflict(path, MergeConflictReason::DeleteEdit, base);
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
        if ambiguous_duplicates(base, ours, theirs) {
            self.conflict(path, MergeConflictReason::ConcurrentSequenceEdit, None);
            return Value::Array(Vec::new());
        }
        let om = mapping(base, ours);
        let tm = mapping(base, theirs);
        let ogaps = insertion_gaps(ours, &om, base.len());
        let tgaps = insertion_gaps(theirs, &tm, base.len());
        let o_order = sequence(&om, ours.len());
        let t_order = sequence(&tm, theirs.len());
        let base_order: Vec<_> = (0..base.len()).collect();
        let o_moved = !monotone(&o_order);
        let t_moved = !monotone(&t_order);
        if o_moved && t_moved && o_order != t_order {
            self.conflict(path, MergeConflictReason::ConcurrentSequenceEdit, None);
            return Value::Array(Vec::new());
        }
        let order = if o_moved {
            &o_order
        } else if t_moved {
            &t_order
        } else {
            &base_order
        };
        let mut result = Vec::new();
        add_gap(
            &mut result,
            base,
            ogaps.first().map_or(&[], Vec::as_slice),
            tgaps.first().map_or(&[], Vec::as_slice),
            0,
            self,
            path,
        );
        for &index in order {
            let oi = om.get(index).copied().flatten();
            let ti = tm.get(index).copied().flatten();
            let at = format!("{path}/{index}");
            if let Some(value) = self.value(
                base.get(index),
                oi.and_then(|n| ours.get(n)),
                ti.and_then(|n| theirs.get(n)),
                &at,
            ) {
                result.push(value);
            }
            add_gap(
                &mut result,
                base,
                ogaps.get(index + 1).map_or(&[], Vec::as_slice),
                tgaps.get(index + 1).map_or(&[], Vec::as_slice),
                index + 1,
                self,
                path,
            );
        }
        Value::Array(result)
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
    let mut matched = vec![None; base.len()];
    let mut used = vec![false; side.len()];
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
        if let Some(&next) = identity(node).and_then(|id| by_id.get(id))
            && let (Some(slot), Some(occupied)) = (matched.get_mut(at), used.get_mut(next))
        {
            *slot = Some(next);
            *occupied = true;
        }
    }
    for (at, node) in base.iter().enumerate() {
        if matched.get(at).is_some_and(Option::is_some) {
            continue;
        }
        if let Some(&(next, 1)) = exact.get(&node.to_string())
            && let (Some(slot), Some(occupied)) = (matched.get_mut(at), used.get_mut(next))
            && !*occupied
        {
            *slot = Some(next);
            *occupied = true;
        }
    }
    if base.len() == side.len() {
        for at in 0..base.len() {
            if let (Some(slot), Some(occupied)) = (matched.get_mut(at), used.get_mut(at))
                && slot.is_none()
                && !*occupied
            {
                *slot = Some(at);
                *occupied = true;
            }
        }
    }
    matched
}

fn ambiguous_duplicates(base: &[Value], ours: &[Value], theirs: &[Value]) -> bool {
    if base == ours || base == theirs {
        return false;
    }
    let mut seen = HashSet::new();
    for node in base {
        if identity(node).is_none() && !seen.insert(node.to_string()) {
            return true;
        }
    }
    false
}

fn add_gap(
    result: &mut Vec<Value>,
    base: &[Value],
    ours_new: &[Value],
    theirs_new: &[Value],
    gap: usize,
    merger: &mut Merger,
    path: &str,
) {
    if ours_new == theirs_new {
        result.extend_from_slice(ours_new);
        return;
    }
    for item in ours_new {
        if let Some(id) = identity(item)
            && theirs_new.iter().any(|other| identity(other) == Some(id))
        {
            merger.conflict(
                &format!("{path}/{gap}"),
                MergeConflictReason::IdentityCollision,
                base.get(gap),
            );
        }
    }
    result.extend_from_slice(ours_new);
    result.extend_from_slice(theirs_new);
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
