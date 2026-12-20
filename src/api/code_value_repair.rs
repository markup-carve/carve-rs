//! Recover a supplied multiline code value when a continuation opens a block.
//! The ordinary writer and its readback check decide which breaks are spellable.

use super::{Entry, Error, Tree, WriterResult};
use crate::api::ByteRange;
use crate::ast::owned::Node;
use crate::view::V;
use crate::write::{
    CodeReadback, NormalizedPaths, for_each_owned_node, for_each_owned_node_mut, node,
};
use std::collections::{HashMap, HashSet};

struct CodeRepair {
    path: String,
    readback_path: String,
    lines: Vec<String>,
    kept: Vec<bool>,
    loss: Entry,
    range: Option<ByteRange>,
    file: Option<String>,
    force_flatten: bool,
    structural_loss: bool,
    has_comment: bool,
}

impl CodeRepair {
    fn original(&self) -> String {
        self.lines.join("\n")
    }

    fn value(&self) -> String {
        let mut out = self.lines.first().cloned().unwrap_or_default();
        for (at, (kept, line)) in self.kept.iter().zip(self.lines.iter().skip(1)).enumerate() {
            // A backtick-ending line needs its padding removed before a retained break.
            if *kept
                && self
                    .lines
                    .get(at)
                    .is_some_and(|previous| previous.trim_end().ends_with('`'))
            {
                out.truncate(out.trim_end_matches([' ', '\t']).len());
            }
            out.push(if *kept { '\n' } else { ' ' });
            out.push_str(line);
        }
        out
    }
}

fn set_code(tree: &mut Tree, path: &str, value: String) -> bool {
    let mut replacement = Some(value);
    let mut changed = false;
    tree.document.with_mut(|doc| {
        for_each_owned_node_mut(doc, &mut |node, at| {
            if at == path
                && let Node::Code(code) = node
                && let Some(value) = replacement.take()
            {
                code.value = value.into();
                changed = true;
            }
            changed
        });
    });
    changed
}

fn set_code_values(tree: &mut Tree, values: &HashMap<String, String>) -> usize {
    let mut changed = 0;
    tree.document.with_mut(|doc| {
        for_each_owned_node_mut(doc, &mut |node, at| {
            if let Some(value) = values.get(at)
                && let Node::Code(code) = node
            {
                code.value = value.clone().into();
                changed += 1;
            }
            false
        });
    });
    changed
}

struct RepairCollector<'a, F> {
    result: &'a WriterResult,
    losses: HashMap<&'a str, (usize, &'a Entry)>,
    mismatch: F,
    found: Vec<CodeRepair>,
    table_cells: Vec<String>,
    line: Option<String>,
}

impl<F: Fn(&str, &str) -> Option<String>> RepairCollector<'_, F> {
    fn loss_for(&self, path: &str) -> Option<&Entry> {
        let value_path = format!("{path}/value");
        [self.losses.get(path), self.losses.get(value_path.as_str())]
            .into_iter()
            .flatten()
            .min_by_key(|(index, _)| index)
            .map(|(_, loss)| *loss)
            .or_else(|| self.result.diagnostics.first())
    }

    fn on_node(&mut self, node: &Node, path: &str) {
        // A stanza line is a structural boundary. Joining its lines would
        // disguise a lost span as a field change (C2-W-124).
        if matches!(node, Node::Line(_)) {
            self.line = Some(format!("{path}/"));
        } else if self
            .line
            .as_ref()
            .is_some_and(|prefix| path.starts_with(prefix))
        {
            return;
        } else {
            self.line = None;
        }
        self.table_cells.retain(|prefix| path.starts_with(prefix));
        if matches!(node, Node::TableCell(_)) {
            self.table_cells.push(format!("{path}/"));
        }
        if let Node::Code(code) = node
            && code.value.contains('\n')
            && let Some(readback_path) = (self.mismatch)(path, &code.value)
            && let Some(mut loss) = self.loss_for(path).cloned()
        {
            let lines: Vec<String> = code.value.split('\n').map(str::to_string).collect();
            // A blank interior line ends the paragraph. Preserve the source and
            // the loss at the code node instead of inventing a field repair.
            if self.table_cells.is_empty()
                && lines
                    .iter()
                    .skip(1)
                    .take(lines.len() - 2)
                    .any(|line| line.trim_matches([' ', '\t']).is_empty())
            {
                return;
            }
            let structural_loss =
                loss.code == "structure-unspellable" && loss.path.as_deref() == Some(path);
            let value_path = format!("{path}/value");
            let related = loss
                .path
                .as_deref()
                .is_some_and(|at| at == path || at == value_path);
            if !related {
                loss.included_by.clear();
                loss.range = None;
                loss.file = None;
            }
            self.found.push(CodeRepair {
                path: path.to_string(),
                readback_path,
                kept: vec![false; lines.len() - 1],
                has_comment: lines.iter().skip(1).any(|line| comment_line(line)),
                lines,
                loss,
                range: code
                    .pos
                    .as_ref()
                    .map(|pos| ByteRange::new(pos.start(), pos.end())),
                file: code
                    .pos
                    .as_ref()
                    .and_then(|pos| pos.file.as_ref().map(ToString::to_string)),
                force_flatten: !self.table_cells.is_empty(),
                structural_loss,
            });
        }
    }
}

fn repairs(
    tree: &Tree,
    result: &WriterResult,
    readback: &CodeReadback,
    paths: &NormalizedPaths,
) -> Vec<CodeRepair> {
    if result.diagnostics.is_empty() {
        return Vec::new();
    }
    readback
        .inspect(&result.output, |parsed| {
            let mut losses = HashMap::new();
            for (index, entry) in result.diagnostics.iter().enumerate() {
                if (entry.code == "structure-unspellable" || entry.code == "field-unspellable")
                    && let Some(path) = entry.path.as_deref()
                {
                    losses.entry(path).or_insert((index, entry));
                }
            }
            let mismatch = |path: &str, value: &str| {
                let mapped = paths.forward(path)?;
                let value_path = format!("{mapped}/value");
                (node::pointer(parsed, &value_path).and_then(V::as_str) != Some(value))
                    .then_some(mapped)
            };
            let mut collector = RepairCollector {
                result,
                losses,
                mismatch,
                found: Vec::new(),
                table_cells: Vec::new(),
                line: None,
            };
            for_each_owned_node(tree.document(), &mut |node, path| {
                collector.on_node(node, path);
                false
            });
            collector.found
        })
        .unwrap_or_default()
}

fn code_flags(result: &WriterResult, repairs: &[CodeRepair], readback: &CodeReadback) -> Vec<bool> {
    if result
        .diagnostics
        .iter()
        .any(|entry| entry.code == "writer-refused")
    {
        return vec![false; repairs.len()];
    }
    let lost_paths: HashSet<&str> = result
        .diagnostics
        .iter()
        .filter_map(|entry| entry.path.as_deref())
        .collect();
    readback
        .inspect(&result.output, |parsed| {
            repairs
                .iter()
                .map(|repair| {
                    let value_path = format!("{}/value", repair.readback_path);
                    let original_value_path = format!("{}/value", repair.path);
                    let read = node::pointer(parsed, &value_path).and_then(V::as_str);
                    read == Some(repair.value().as_str())
                        && !lost_paths.contains(repair.path.as_str())
                        && !lost_paths.contains(original_value_path.as_str())
                })
                .collect()
        })
        .unwrap_or_else(|| vec![false; repairs.len()])
}

fn reads_code(result: &WriterResult, repairs: &[CodeRepair], readback: &CodeReadback) -> bool {
    code_flags(result, repairs, readback)
        .into_iter()
        .all(|kept| kept)
}

/// A bounded number of full-tree checks keeps a long supplied value linear.
const MAX_RESTORE_PROBES: usize = 64;
const INITIAL_RESTORE_GROUPS: usize = 32;

// C2-W-016: a comment-only continuation always interrupts a code span.
// Keep it out of the batch so it cannot invalidate unrelated safe breaks.
fn comment_line(line: &str) -> bool {
    line.trim_start_matches([' ', '\t']).starts_with("%%")
}

fn looks_like_ordered_marker(line: &str) -> bool {
    let bytes = line.trim_start_matches([' ', '\t']).as_bytes();
    let mut end = 0;
    while bytes.get(end).is_some_and(u8::is_ascii_alphanumeric) {
        end += 1;
    }
    end > 0
        && matches!(bytes.get(end), Some(b'.' | b')'))
        && matches!(bytes.get(end + 1), Some(b' ' | b'\t'))
}

fn one_structural_marker(repair: &CodeRepair) -> bool {
    repair.structural_loss
        && !repair.has_comment
        && repair
            .lines
            .iter()
            .skip(1)
            .filter(|line| looks_like_ordered_marker(line))
            .count()
            == 1
}

fn padded_backtick_before_marker(repair: &CodeRepair, at: usize) -> bool {
    let before = repair.lines.get(at);
    let after = repair.lines.get(at + 1);
    before.is_some_and(|line| line.ends_with([' ', '\t']) && line.trim_end().ends_with('`'))
        && after.is_some_and(|line| looks_like_ordered_marker(line))
}

struct CodeRestorer<'a, F> {
    candidate: Tree,
    repairs: Vec<CodeRepair>,
    current: WriterResult,
    write: &'a F,
    readback: &'a CodeReadback,
    probes: usize,
}

impl<F: Fn(&Tree) -> Result<WriterResult, Error>> CodeRestorer<'_, F> {
    fn mark(&mut self, index: usize, start: usize, end: usize, kept: bool) -> bool {
        let Some(repair) = self.repairs.get_mut(index) else {
            return false;
        };
        let Some(flags) = repair.kept.get_mut(start..end) else {
            return false;
        };
        for flag in flags {
            *flag = kept;
        }
        set_code(&mut self.candidate, &repair.path, repair.value())
    }

    fn probe_group(&mut self, index: usize, start: usize, end: usize) -> bool {
        if self.probes >= MAX_RESTORE_PROBES {
            return false;
        }
        if !self.mark(index, start, end, true) {
            return false;
        }
        self.probes += 1;
        if let Ok(result) = (self.write)(&self.candidate)
            && reads_code(&result, &self.repairs, self.readback)
        {
            self.current = result;
            return true;
        }
        self.mark(index, start, end, false);
        false
    }

    fn try_group(&mut self, index: usize, start: usize, end: usize) {
        if self
            .repairs
            .get(index)
            .is_some_and(|repair| (start..end).any(|at| padded_backtick_before_marker(repair, at)))
        {
            if end - start > 1 {
                let middle = start + (end - start) / 2;
                self.try_group(index, middle, end);
                self.try_group(index, start, middle);
            }
            return;
        }
        if self.probes >= MAX_RESTORE_PROBES || self.probe_group(index, start, end) {
            return;
        }
        if end - start > 1 {
            let middle = start + (end - start) / 2;
            self.try_group(index, middle, end);
            self.try_group(index, start, middle);
        }
    }

    fn groups_for_single(&self, batch: usize) -> std::collections::VecDeque<(usize, usize, usize)> {
        let mut groups = std::collections::VecDeque::new();
        for index in 0..self.repairs.len() {
            if self
                .repairs
                .get(index)
                .is_some_and(|repair| repair.force_flatten)
            {
                continue;
            }
            let len = self
                .repairs
                .get(index)
                .map_or(0, |repair| repair.kept.len());
            let mut start = 0;
            while start < len {
                let end = (start + batch).min(len);
                for at in start..end {
                    if self.repairs.get(index).and_then(|r| r.kept.get(at)) == Some(&true) {
                        if start < at {
                            groups.push_back((index, start, at));
                        }
                        start = at + 1;
                    }
                }
                if start < end {
                    groups.push_back((index, start, end));
                }
                start = end;
            }
        }
        groups
    }

    fn groups_for(
        &self,
        likely_safe: bool,
        skip_structural: bool,
    ) -> std::collections::VecDeque<(usize, usize, usize)> {
        let mut groups = std::collections::VecDeque::new();
        for (index, repair) in self.repairs.iter().enumerate() {
            if repair.force_flatten
                || (!likely_safe && skip_structural && one_structural_marker(repair))
            {
                continue;
            }
            let mut start = None;
            for at in 0..repair.kept.len() {
                let skipped = padded_backtick_before_marker(repair, at)
                    || repair
                        .lines
                        .get(at + 1)
                        .is_some_and(|line| comment_line(line));
                let likely = repair
                    .lines
                    .get(at + 1)
                    .is_some_and(|line| !looks_like_ordered_marker(line));
                if !skipped
                    && !repair.kept.get(at).copied().unwrap_or(false)
                    && likely == likely_safe
                {
                    start.get_or_insert(at);
                } else if let Some(begin) = start.take() {
                    groups.push_back((index, begin, at));
                }
            }
            if let Some(begin) = start {
                groups.push_back((index, begin, repair.kept.len()));
            }
        }
        groups
    }

    fn try_likely_batch(&mut self) -> bool {
        let mut changes = HashMap::new();
        for repair in &mut self.repairs {
            if repair.force_flatten {
                continue;
            }
            let mut changed = false;
            for at in 0..repair.kept.len() {
                if repair.lines.get(at + 1).is_some_and(|line| {
                    !comment_line(line) && (repair.has_comment || !looks_like_ordered_marker(line))
                }) && !padded_backtick_before_marker(repair, at)
                    && let Some(flag) = repair.kept.get_mut(at)
                {
                    *flag = true;
                    changed = true;
                }
            }
            if changed {
                changes.insert(repair.path.clone(), repair.value());
            }
        }
        if changes.is_empty() {
            return true;
        }
        if set_code_values(&mut self.candidate, &changes) != changes.len() {
            self.revert_likely_batch(&changes);
            return false;
        }
        self.probes += 1;
        if let Ok(result) = (self.write)(&self.candidate)
            && reads_code(&result, &self.repairs, self.readback)
        {
            self.current = result;
            return true;
        }
        self.revert_likely_batch(&changes);
        false
    }

    fn revert_likely_batch(&mut self, changed: &HashMap<String, String>) {
        let mut flattened = HashMap::new();
        for repair in &mut self.repairs {
            if !changed.contains_key(&repair.path) {
                continue;
            }
            repair.kept.fill(false);
            flattened.insert(repair.path.clone(), repair.value());
        }
        set_code_values(&mut self.candidate, &flattened);
    }

    fn visit_groups(&mut self, mut groups: std::collections::VecDeque<(usize, usize, usize)>) {
        let mut from_back = true;
        while let Some((index, start, end)) = if from_back {
            groups.pop_back()
        } else {
            groups.pop_front()
        } {
            from_back = !from_back;
            self.try_group(index, start, end);
        }
    }

    // Joining an indented continuation can turn its preceding line into
    // a block opener. Prefer keeping the break before the combined line
    // when it competes with the following break.
    fn prefer_joined_lines(&mut self) {
        for index in 0..self.repairs.len() {
            let Some(repair) = self.repairs.get(index) else {
                continue;
            };
            if repair.force_flatten {
                continue;
            }
            let starts: Vec<_> = repair
                .lines
                .windows(3)
                .enumerate()
                .filter_map(|(at, lines)| {
                    let [line, next, _] = lines else { return None };
                    (at > 0 && !line.starts_with([' ', '\t']) && next.starts_with([' ', '\t']))
                        .then(|| at - 1)
                })
                .collect();
            for at in starts {
                self.try_group(index, at, at + 1);
            }
        }
    }

    fn restore(&mut self) {
        self.prefer_joined_lines();
        if self.repairs.len() > 1 {
            if !self.try_likely_batch() {
                self.visit_groups(self.groups_for(true, false));
            }
            self.visit_groups(self.groups_for(false, true));
            return;
        }
        let breaks = self
            .repairs
            .iter()
            .map(|repair| repair.kept.len())
            .sum::<usize>();
        if breaks <= MAX_RESTORE_PROBES && !self.repairs.iter().any(|repair| repair.has_comment) {
            let batch = breaks.div_ceil(INITIAL_RESTORE_GROUPS).max(1);
            let mut pending = self.groups_for_single(batch);
            while let Some((index, start, end)) = pending.pop_back() {
                self.try_group(index, start, end);
            }
            return;
        }
        // Try all likely continuations together before spending bounded probes.
        if !self.try_likely_batch() {
            self.visit_groups(self.groups_for(true, false));
        }
        self.visit_groups(self.groups_for(false, false));
    }

    fn finish(mut self, tree: &Tree) -> WriterResult {
        let mut reported: HashSet<String> = self
            .current
            .diagnostics
            .iter()
            .filter_map(|entry| entry.path.clone())
            .collect();
        for repair in self.repairs.drain(..) {
            if repair.value() == repair.original() {
                continue;
            }
            let path = format!("{}/value", repair.path);
            if !reported.insert(path.clone()) {
                continue;
            }
            let mut loss = repair.loss;
            loss.code = "field-unspellable".into();
            loss.path = Some(path);
            loss.message = "Carve source cannot spell field value of a code node here".into();
            loss.range = repair.range.or(loss.range);
            loss.file = repair.file.or(loss.file);
            self.current.diagnostics.push(loss);
        }
        let arena = crate::Arena::new();
        let document = tree.document().in_arena(&arena);
        self.current.diagnostics =
            crate::write::in_document_order(V::Doc(&document), self.current.diagnostics);
        self.current
    }
}

/// Retry only a reported code value. Keep each break that the complete tree reads back.
pub(super) fn repair(
    tree: &Tree,
    first: WriterResult,
    readback: &CodeReadback,
    normalizes: bool,
    write: impl Fn(&Tree) -> Result<WriterResult, Error>,
) -> WriterResult {
    if first.diagnostics.is_empty() {
        return first;
    }
    let mut has_multiline_code = false;
    for_each_owned_node(tree.document(), &mut |node, _| {
        has_multiline_code = matches!(node, Node::Code(code) if code.value.contains('\n'));
        has_multiline_code
    });
    if !has_multiline_code {
        return first;
    }
    let paths = NormalizedPaths::of_tree(tree, normalizes);
    let repairs = repairs(tree, &first, readback, &paths);
    if repairs.is_empty() {
        return first;
    }
    let mut candidate = tree.clone_for_write_repair();
    let flattened: HashMap<String, String> = repairs
        .iter()
        .map(|repair| (repair.path.clone(), repair.value()))
        .collect();
    if set_code_values(&mut candidate, &flattened) != repairs.len() {
        return first;
    }
    let Ok(current) = write(&candidate) else {
        return first;
    };
    let flags = code_flags(&current, &repairs, readback);
    let mut kept = Vec::new();
    let mut originals = HashMap::new();
    for (repair, valid) in repairs.into_iter().zip(flags) {
        if valid {
            kept.push(repair);
        } else {
            let original = repair.original();
            originals.insert(repair.path, original);
        }
    }
    if set_code_values(&mut candidate, &originals) != originals.len() {
        return first;
    }
    if kept.is_empty() {
        return first;
    }
    let Ok(current) = write(&candidate) else {
        return first;
    };
    if !reads_code(&current, &kept, readback) {
        return first;
    }
    let mut run = CodeRestorer {
        candidate,
        repairs: kept,
        current,
        write: &write,
        readback,
        probes: 0,
    };
    run.restore();
    run.finish(tree)
}
