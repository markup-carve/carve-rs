//! C2-W-091: a group of one paragraph whose authored text, tree and per-node state equal an earlier group's of
//! the same write reads the same texts in its rounds and decides the same escapes, so it takes that group's result
//! instead of running them again. Its repair work still counts toward the budget of C2-W-133.

use super::inline::AltForm;
use super::node::{N, id, span, trees_equal};
use super::state::{Below, Facts, GroupCertificate, Loss, Writer};
use crate::ast::NodeKind;
use crate::hash::{AddrMap, AddrSet};
use crate::view::{Arr, V};
use crate::write::lost::Places;
use crate::write::node::kind;
use std::collections::HashMap;

/// The per-node state of a group, by the place of each node in the group's walk (`group_node_ids`).
#[derive(Clone, PartialEq, Default)]
pub struct Snapshot {
    attempts: Vec<(usize, usize, Mapped)>,
    link_escapes: Placed,
    escapes: Vec<(usize, Vec<usize>)>,
    lost: Vec<(usize, Places)>,
    lost_keys: Vec<(usize, Vec<String>)>,
    forms: Vec<(usize, u32)>,
    round_forms: Vec<usize>,
    glued: Vec<usize>,
    braced_anyway: Vec<usize>,
    colon_runs: Vec<(usize, usize)>,
    kinds_below: Vec<(usize, u8)>,
    below_list: Vec<(usize, Below)>,
    indented: Vec<(usize, bool)>,
    read_comments: Vec<usize>,
    open_colons: Vec<usize>,
    top_blocks: Vec<usize>,
    open_above: Vec<(usize, usize)>,
    link_brackets: Vec<(usize, (usize, usize))>,
    case_eight_links: Vec<usize>,
    escaped_lone_carets: Vec<usize>,
    pending_links: Vec<usize>,
    note_carets: Vec<usize>,
    placed_alts: Vec<(usize, AltForm)>,
    unknown_alts: Vec<usize>,
    unknown_srcs: Vec<usize>,
    collapsed_reads: Vec<(usize, Vec<(String, bool)>)>,
    facts: Vec<(usize, Facts)>,
    wrap_points: Vec<(usize, Vec<usize>)>,
    wrap_starts: Vec<usize>,
}

fn entries<T: Clone>(map: &AddrMap<usize, T>, ids: &[usize]) -> Vec<(usize, T)> {
    if map.is_empty() {
        return Vec::new();
    }
    ids.iter()
        .enumerate()
        .filter_map(|(i, n)| map.get(n).map(|v| (i, v.clone())))
        .collect()
}

fn members(set: &AddrSet<usize>, ids: &[usize]) -> Vec<usize> {
    if set.is_empty() {
        return Vec::new();
    }
    ids.iter()
        .enumerate()
        .filter(|(_, n)| set.contains(*n))
        .map(|(i, _)| i)
        .collect()
}

fn put<T>(map: &mut AddrMap<usize, T>, ids: &[usize], from: Vec<(usize, T)>) {
    if !map.is_empty() {
        for n in ids {
            map.remove(n);
        }
    }
    for (i, v) in from {
        if let Some(&n) = ids.get(i) {
            map.insert(n, v);
        }
    }
}

fn put_set(set: &mut AddrSet<usize>, ids: &[usize], from: Vec<usize>) {
    if !set.is_empty() {
        for n in ids {
            set.remove(n);
        }
    }
    set.extend(from.into_iter().filter_map(|i| ids.get(i).copied()));
}

/// The nodes of `group` in the order of `group_node_ids`, so equal groups map node for node.
fn group_nodes(group: Arr<'_>) -> Vec<N<'_>> {
    fn walk<'t>(v: V<'t>, out: &mut Vec<N<'t>>) {
        if let V::Json(value) = v {
            walk_json(value, out);
        } else if let V::Imp(value) = v {
            walk_json(value, out);
        } else if let V::Pos(_) | V::Attrs(_) | V::Marker(_) | V::Task(_) = v {
            out.push(v);
        } else if let Some(items) = v.as_array() {
            for item in items {
                walk(item, out);
            }
        } else if v.is_object() {
            out.push(v);
            v.each(&mut |_, value| walk(value, out));
        }
    }
    fn walk_json<'t, J: crate::view::JsonTree>(value: &'t J, out: &mut Vec<N<'t>>) {
        if let Some(items) = value.items() {
            for item in items {
                walk_json(item, out);
            }
        } else if let Some(entries) = value.entries() {
            out.push(value.view());
            entries.for_each(|(_, item)| walk_json(item, out));
        }
    }
    let mut out = Vec::new();
    for node in group {
        walk(node, &mut out);
    }
    out
}

/// Escapes that name nodes, each node by its place in the walk.
type Mapped = Vec<(usize, usize)>;

/// [`Mapped`] escapes by the place of the node they belong to.
type Placed = Vec<(usize, Mapped)>;

fn placed(map: &AddrMap<usize, Vec<(N<'_>, usize)>>, ids: &[usize]) -> Option<Placed> {
    if map.is_empty() {
        return Some(Vec::new());
    }
    let mut out = Vec::new();
    for (i, n) in ids.iter().enumerate() {
        let Some(list) = map.get(n) else { continue };
        let mut mapped = Vec::with_capacity(list.len());
        for (m, at) in list {
            mapped.push((ids.iter().position(|&k| k == id(*m))?, *at));
        }
        out.push((i, mapped));
    }
    Some(out)
}

fn unplace<'t>(from: &[(usize, usize)], nodes: &[N<'t>]) -> Vec<(N<'t>, usize)> {
    from.iter()
        .filter_map(|&(i, at)| nodes.get(i).map(|&n| (n, at)))
        .collect()
}

/// The state of the nodes `ids`, `None` where one of them holds state that names other nodes, which a later
/// group could not take over.
fn snapshot(w: &Writer<'_>, ids: &[usize]) -> Option<Snapshot> {
    let attempts = if w.sp.attempts.is_empty() {
        Vec::new()
    } else {
        let mut out = Vec::new();
        for (i, n) in ids.iter().enumerate() {
            let Some(a) = w.sp.attempts.get(n) else {
                continue;
            };
            let mut mapped = Vec::with_capacity(a.escapes.len());
            for (m, at) in &a.escapes {
                mapped.push((ids.iter().position(|&k| k == id(*m))?, *at));
            }
            out.push((i, a.step, mapped));
        }
        out
    };
    Some(Snapshot {
        attempts,
        link_escapes: placed(&w.link_escapes, ids)?,
        escapes: entries(&w.sp.escapes, ids),
        lost: entries(&w.sp.lost.0, ids),
        lost_keys: entries(&w.sp.lost_keys, ids),
        forms: entries(&w.forms, ids),
        round_forms: members(&w.round_forms, ids),
        glued: members(&w.glued, ids),
        braced_anyway: members(&w.braced_anyway, ids),
        colon_runs: entries(&w.colon_runs, ids),
        kinds_below: entries(&w.below.kinds, ids),
        below_list: entries(&w.below_list, ids),
        indented: entries(&w.indented, ids),
        read_comments: members(&w.read_comments, ids),
        open_colons: members(&w.open_colons, ids),
        top_blocks: members(&w.top_blocks, ids),
        open_above: entries(&w.open_above, ids),
        link_brackets: entries(&w.link_brackets, ids),
        case_eight_links: members(&w.notes.case_eight, ids),
        escaped_lone_carets: members(&w.notes.escaped_lone, ids),
        pending_links: members(&w.notes.pending, ids),
        note_carets: members(&w.notes.bare, ids),
        placed_alts: entries(&w.notes.placed_alts, ids),
        unknown_alts: members(&w.unknown_alts, ids),
        unknown_srcs: members(&w.unknown_srcs, ids),
        collapsed_reads: entries(&w.collapsed_reads, ids),
        facts: w
            .facts
            .as_ref()
            .map(|f| entries(f, ids))
            .unwrap_or_default(),
        wrap_points: w
            .wrap_points
            .as_ref()
            .map(|f| entries(f, ids))
            .unwrap_or_default(),
        wrap_starts: w
            .wrap_starts
            .as_ref()
            .map(|f| members(f, ids))
            .unwrap_or_default(),
    })
}

fn restore<'t>(w: &mut Writer<'t>, ids: &[usize], nodes: &[N<'t>], s: Snapshot) {
    put(
        &mut w.sp.attempts,
        ids,
        s.attempts
            .iter()
            .map(|(i, step, list)| {
                let attempt = super::state::Attempt {
                    step: *step,
                    escapes: unplace(list, nodes),
                };
                (*i, attempt)
            })
            .collect(),
    );
    put(
        &mut w.link_escapes,
        ids,
        s.link_escapes
            .iter()
            .map(|(i, list)| (*i, unplace(list, nodes)))
            .collect(),
    );
    put(&mut w.sp.escapes, ids, s.escapes);
    put(&mut w.sp.lost.0, ids, s.lost);
    put(&mut w.sp.lost_keys, ids, s.lost_keys);
    put(&mut w.forms, ids, s.forms);
    put_set(&mut w.round_forms, ids, s.round_forms);
    put_set(&mut w.glued, ids, s.glued);
    put_set(&mut w.braced_anyway, ids, s.braced_anyway);
    put(&mut w.colon_runs, ids, s.colon_runs);
    put(&mut w.below.kinds, ids, s.kinds_below);
    put(&mut w.below_list, ids, s.below_list);
    put(&mut w.indented, ids, s.indented);
    put_set(&mut w.read_comments, ids, s.read_comments);
    put_set(&mut w.open_colons, ids, s.open_colons);
    put_set(&mut w.top_blocks, ids, s.top_blocks);
    put(&mut w.open_above, ids, s.open_above);
    put(&mut w.link_brackets, ids, s.link_brackets);
    put_set(&mut w.notes.case_eight, ids, s.case_eight_links);
    put_set(&mut w.notes.escaped_lone, ids, s.escaped_lone_carets);
    put_set(&mut w.notes.pending, ids, s.pending_links);
    put_set(&mut w.notes.bare, ids, s.note_carets);
    put(&mut w.notes.placed_alts, ids, s.placed_alts);
    put_set(&mut w.unknown_alts, ids, s.unknown_alts);
    put_set(&mut w.unknown_srcs, ids, s.unknown_srcs);
    put(&mut w.collapsed_reads, ids, s.collapsed_reads);
    if let Some(f) = w.facts.as_mut() {
        put(f, ids, s.facts);
    }
    if let Some(f) = w.wrap_points.as_mut() {
        put(f, ids, s.wrap_points);
    }
    if let Some(f) = w.wrap_starts.as_mut() {
        put_set(f, ids, s.wrap_starts);
    }
}

/// What one group of the memo left behind.
#[derive(Clone)]
struct Taken<'t> {
    node: N<'t>,
    before: Snapshot,
    after: Snapshot,
    boundaries: Vec<(usize, super::boundaries::Recorded)>,
    lines: Vec<String>,
    /// The losses, each with the place of its node in the group's walk.
    losses: Vec<(Loss, Option<usize>)>,
    work: (usize, usize),
    certificate: GroupCertificate,
    links: (bool, bool),
}

#[derive(Clone, Default)]
pub struct GroupMemo<'t> {
    taken: HashMap<String, Vec<Taken<'t>>>,
    /// The source lengths that more than one paragraph has. A paragraph of any other length equals no other one.
    shared_lengths: AddrSet<usize>,
}

/// A group that may be taken from or kept in the memo, with its state before the rounds.
pub struct Pending<'t> {
    key: String,
    node: N<'t>,
    group: Arr<'t>,
    ids: std::rc::Rc<Vec<usize>>,
    before: Snapshot,
    work: (usize, usize),
    losses: usize,
}

/// The group of one paragraph at `from`, where the memo can serve it: not the first group, whose spelling
/// depends on the blank line above, and with a source to tell equal authored texts apart.
pub fn pending<'t>(
    w: &Writer<'t>,
    nodes: Arr<'t>,
    from: usize,
    first: bool,
) -> Option<Pending<'t>> {
    if first {
        return None;
    }
    let node = nodes.get(from)?;
    if kind(node) != NodeKind::Paragraph {
        return None;
    }
    let (start, end) = span(node)?;
    if !w
        .group_memo
        .shared_lengths
        .contains(&end.checked_sub(start)?)
    {
        return None;
    }
    let key = w.authored.as_deref()?.get(start..end)?.to_string();
    let group = nodes.slice(from, from + 1)?;
    let ids = super::group_node_ids(w, group);
    let before = snapshot(w, &ids)?;
    Some(Pending {
        key,
        node,
        group,
        ids,
        before,
        work: replayed_work(w),
        losses: w.sp.losses.len(),
    })
}

/// The repair work so far that an equal group would draw again: a kept candidate is parsed once in a write.
fn replayed_work(w: &Writer<'_>) -> (usize, usize) {
    let kept = w.collapsed_candidates.work;
    (
        w.work_chars.saturating_sub(kept.0),
        w.parses.saturating_sub(kept.1),
    )
}

impl<'t> GroupMemo<'t> {
    /// The memo of a document with the blocks `nodes`.
    pub fn of(nodes: Arr<'_>) -> Self {
        let mut seen = AddrSet::default();
        let shared_lengths = nodes
            .iter()
            .filter(|node| kind(*node) == NodeKind::Paragraph)
            .filter_map(|node| span(node).and_then(|(start, end)| end.checked_sub(start)))
            .filter(|&length| !seen.insert(length))
            .collect();
        Self {
            taken: HashMap::new(),
            shared_lengths,
        }
    }

    /// Writes the group of `p` as the equal earlier group was written, where its work fits the budget.
    pub fn take(&self, w: &mut Writer<'t>, p: &Pending<'t>) -> bool {
        let Some(found) = self.taken.get(&p.key).and_then(|list| {
            list.iter()
                .find(|t| t.before == p.before && trees_equal(t.node, p.node))
        }) else {
            return false;
        };
        let limit = w.work_limit.min(w.work_cap);
        if w.work_chars.saturating_add(found.work.0) > limit {
            return false;
        }
        w.work_chars += found.work.0;
        w.parses += found.work.1;
        let nodes = group_nodes(p.group);
        if nodes.len() != p.ids.len() {
            return false;
        }
        restore(w, &p.ids, &nodes, found.after.clone());
        if let Some(edges) = &mut w.boundaries {
            put(&mut edges.0, &p.ids, found.boundaries.clone());
        }
        for (loss, at) in &found.losses {
            let mut loss = loss.clone();
            loss.node = at.and_then(|i| p.ids.get(i).copied());
            w.sp.losses.push(loss);
        }
        w.lines.clone_from(&found.lines);
        w.group_certificate = found.certificate;
        (w.link_bracket_fallback, w.saw_link) = found.links;
        true
    }

    /// Keeps the result of the group of `p`, written in one group of one node, where nothing in it names a node
    /// another group could not map and its rounds stayed inside the budget.
    pub fn keep(&mut self, w: &Writer<'t>, p: Pending<'t>, end: usize, from: usize) {
        if end != from + 1
            || w.work_chars > w.work_limit.min(w.work_cap)
            || p.ids.iter().any(|n| w.caption_parts.contains_key(n))
        {
            return;
        }
        let Some(after) = snapshot(w, &p.ids) else {
            return;
        };
        let mut losses = Vec::new();
        for loss in w.sp.losses.get(p.losses..).unwrap_or_default() {
            let at = match loss.node {
                Some(n) => match p.ids.iter().position(|&m| m == n) {
                    Some(i) => Some(i),
                    None => return,
                },
                None => None,
            };
            losses.push((loss.clone(), at));
        }
        let work = replayed_work(w);
        let list = self.taken.entry(p.key).or_default();
        if list.len() >= MAX_TAKEN_PER_TEXT
            || list
                .iter()
                .any(|t| t.before == p.before && trees_equal(t.node, p.node))
        {
            return;
        }
        list.push(Taken {
            node: p.node,
            before: p.before,
            after,
            boundaries: w
                .boundaries
                .as_ref()
                .map(|edges| entries(&edges.0, &p.ids))
                .unwrap_or_default(),
            lines: w.lines.clone(),
            losses,
            work: (work.0 - p.work.0, work.1 - p.work.1),
            certificate: w.group_certificate,
            links: (w.link_bracket_fallback, w.saw_link),
        });
    }
}

/// Distinct states of one authored text the memo keeps.
const MAX_TAKEN_PER_TEXT: usize = 4;

#[cfg(test)]
mod tests {
    use super::super::{PAIR_SCANS, Pool, Settings, format_view};
    use crate::view::V;

    /// The output of `fmt` on `src` and the groups that ran their own rounds.
    fn format(src: &str) -> (String, usize) {
        let arena = crate::Arena::for_input(src);
        let doc = crate::parse_resolved_in(src, &crate::RenderOptions::default(), &arena)
            .unwrap_or_default();
        let pool = Pool::new();
        let before = PAIR_SCANS.with(std::cell::Cell::get);
        let (out, _) = format_view(V::Doc(&doc), &pool, Some(src), &Settings::default());
        (out, PAIR_SCANS.with(std::cell::Cell::get) - before)
    }

    /// carve-rs#4914: equal paragraphs run their rounds once, and write the bytes each would alone.
    #[test]
    fn equal_paragraphs_take_the_earlier_rounds() {
        for shape in [r"\[^[\`[`[[^]\[]][]\[", "[a *[a][]*[x]: /u", "x<a:b>=}"] {
            let (one, _) = format(&format!("{shape}\n"));
            let (few, few_runs) = format(&format!("{shape}\n\n").repeat(4));
            let (many, many_runs) = format(&format!("{shape}\n\n").repeat(64));
            assert_eq!(few, [one.trim_end(); 4].join("\n\n") + "\n", "{shape}");
            assert_eq!(
                many,
                vec![one.trim_end(); 64].join("\n\n") + "\n",
                "{shape}"
            );
            assert_eq!(few_runs, many_runs, "{shape}");
        }
    }

    /// carve-rs#5338: each equal group records its flattened caption block.
    #[test]
    fn equal_flattened_captions_report_the_same_losses() {
        use serde_json::json;
        let one = "![x](i)\n^ y";
        let src = [one; 4].join("\n\n") + "\n";
        let blocks: Vec<_> = (0..4)
            .map(|k| {
                let start = k * (one.len() + 2);
                json!({"type": "paragraph", "role": "image",
                    "pos": {"startOffset": start, "endOffset": start + one.len()},
                    "children": [{"type": "image", "src": "i", "alt": "x"}],
                    "caption": {"type": "caption", "children": [{"type": "div", "children": [
                        {"type": "paragraph", "children": [{"type": "text", "value": "y"}]}]}]}})
            })
            .collect();
        let doc = json!({"type": "document", "astVersion": "3.0", "children": blocks});
        let pool = Pool::new();
        let settings = Settings {
            source: Some(src.clone()),
            ..Settings::default()
        };
        let (out, losses) = format_view(V::Json(&doc), &pool, Some(&src), &settings);
        assert_eq!(out, src);
        let paths: Vec<_> = losses.iter().filter_map(|e| e.path.clone()).collect();
        let expected: Vec<_> = (0..4)
            .map(|k| format!("/children/{k}/caption/children/0"))
            .collect();
        assert_eq!(paths, expected);
    }

    /// An equal text whose tree differs runs its own rounds.
    #[test]
    fn a_paragraph_with_other_attributes_runs_its_rounds() {
        let src = "a <b> [c]\n\n{.c}\na <b> [c]\n\na <b> [c]\n\n{#d}\na <b> [c]\n";
        assert_eq!(format(src).0, src.replace("<b>", "\\<b>"));
    }
}
