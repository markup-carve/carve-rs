//! Source lint under C2-W-103 to C2-W-109.

use crate::diagnostic::Diagnostic;
use crate::source::Source;
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

mod braced;
mod controls;
mod data_attrs;
mod data_model;
mod fix_heading_ids;
#[cfg(any(carve_internal, feature = "fs"))]
#[doc(hidden)]
pub use fix_heading_ids::apply as fix_heading_ids;
mod data_rules;
mod data_runtime;
mod includes;
mod lines;
mod nodes;
mod pairs;
mod plus;
mod semantic_names;
// The command line (fs feature) and the conformance tests call it.
#[cfg_attr(not(feature = "fs"), allow(unused_imports))]
#[doc(hidden)]
pub use plus::fixes as plus_fixes;
mod snippets;
use crate::view::V;
mod walk;

/// Rule switches and platform selection for a lint run.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct LintOptions {
    /// Heading id policy used to resolve fragment targets.
    pub heading_ids: crate::options::HeadingIds,
    /// Whether raw HTML blocks contribute rendered anchors.
    pub raw_html: bool,
    /// A rule id mapped to `on` or `off`.
    pub rules: HashMap<String, String>,
    /// Platform names, currently `github`.
    pub platforms: Vec<String>,
    /// Turns on the migration notices, the rules whose default is `upgrade` (C2-W-156).
    pub upgrade: bool,
    /// Registered extensions that may contribute generated IDs.
    pub extensions: Vec<String>,
    /// Include expansion for lint of an entry document (C2-N-085).
    pub includes: Option<crate::include::Includes>,
}

mod catalog {
    include!(concat!(env!("OUT_DIR"), "/lint_catalog_gen.rs"));
}

/// The `default` of a catalog row; `Upgrade` marks a migration notice (C2-W-156).
enum RowDefault {
    On,
    Off,
    Upgrade,
}

/// What `active` reads of a catalog row, indexed by rule id once.
struct Row {
    usable: bool,
    default: RowDefault,
    modeled: bool,
}

fn rows() -> &'static HashMap<&'static str, Row> {
    static ROWS: OnceLock<HashMap<&'static str, Row>> = OnceLock::new();
    ROWS.get_or_init(|| {
        let mut rows = HashMap::new();
        for &(id, usable, default) in catalog::ROWS {
            rows.entry(id).or_insert_with(|| Row {
                usable,
                default: match default {
                    "on" => RowDefault::On,
                    "upgrade" => RowDefault::Upgrade,
                    _ => RowDefault::Off,
                },
                modeled: data_rules::modeled_ids().contains(id),
            });
        }
        rows
    })
}

fn active(code: &str, opts: &LintOptions) -> bool {
    let Some(row) = rows().get(code) else {
        return false;
    };
    !row.modeled && row_active(code, row, opts)
}

fn active_catalog(code: &str, opts: &LintOptions) -> bool {
    rows()
        .get(code)
        .is_some_and(|row| row_active(code, row, opts))
}

fn row_active(code: &str, row: &Row, opts: &LintOptions) -> bool {
    if !row.usable {
        return false;
    }
    if code.starts_with("platform-") && !opts.platforms.iter().any(|p| p == "github") {
        return false;
    }
    opts.rules.get(code).map_or(
        match row.default {
            RowDefault::On => true,
            RowDefault::Off => false,
            RowDefault::Upgrade => opts.upgrade,
        },
        |setting| setting == "on",
    )
}

/// C2-W-156, C2-B-231: the line-1 frontmatter declares with `carve` or
/// `carve-version` a version below 0.2 (`0`, `0.0`, `0.1`, `0.1.13`).
fn declares_below_0_2(tree: V<'_>) -> bool {
    let Some(first) = tree
        .at("children")
        .as_array()
        .and_then(crate::view::Arr::first)
    else {
        return false;
    };
    if first.at("type").as_str() != Some("frontmatter")
        || first.field("/pos/startLine").as_i64() != Some(1)
    {
        return false;
    }
    first.at("value").as_str().is_some_and(|text| {
        text.lines().any(|line| {
            let line = line.trim_start_matches([' ', '\t']);
            let Some((key, version)) = line.split_once(':') else {
                return false;
            };
            let version = version.trim_matches([' ', '\t', '\r']);
            let mut parts = version.split('.').map(|part| part.trim_start_matches('0'));
            matches!(key, "carve" | "carve-version")
                && version
                    .split('.')
                    .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
                && parts.next() == Some("")
                && parts.next().is_none_or(|minor| matches!(minor, "" | "1"))
        })
    })
}

/// Runs enabled lint rules and returns catalog diagnostics in source order.
#[must_use]
pub fn lint(source: &str, opts: &LintOptions) -> Vec<Diagnostic> {
    lint_keeping(source, opts, None)
}

/// [`lint`] that leaves in `kept` the parse product under the lint's parse
/// options, from the pass that gave its parse findings, so a prepared lint
/// parses once (carve-rs#5497).
pub(crate) fn lint_keeping(
    source: &str,
    opts: &LintOptions,
    kept: Option<&mut Option<crate::Kept>>,
) -> Vec<Diagnostic> {
    let includes = opts.includes.is_some() && source.contains("{{");
    let parse = crate::Options {
        includes: opts.includes.clone().filter(|_| includes),
        heading_ids: opts.heading_ids,
        raw_html: opts.raw_html,
        ..crate::Options::default()
    };
    // The include walk reads the tree of the expansion that reports the parse findings, when
    // that is the tree a default render expands; `raw_html` does not change it.
    let walk = includes && opts.heading_ids == crate::options::HeadingIds::default();
    let same = !includes && opts.heading_ids == crate::options::HeadingIds::default();
    let declared = std::cell::OnceCell::new();
    let mut kept = kept;
    let expanded = opts.includes.is_some() && !includes;
    let (mut out, diagnostics) = crate::with_lint_tree_keeping(
        source,
        &crate::Options::default(),
        &parse,
        same || walk,
        if walk { None } else { keep(&mut kept, expanded) },
        |tree, arena| {
            // The entry's declaration controls notices in the entry source.
            let opts = if !opts.upgrade && tree.is_some_and(declares_below_0_2) {
                declared.get_or_init(|| LintOptions {
                    upgrade: true,
                    ..opts.clone()
                })
            } else {
                opts
            };
            let mut found = lint_core(source, opts, tree, arena);
            if !includes
                && found.iter().any(|d| d.code == "unused-footnote-definition")
                && let Some(V::Doc(doc)) = tree
            {
                let used = copied_note_uses(doc);
                retain_used_notes(&mut found, &used);
            }
            found
        },
    );
    let mut scanned = None;
    let diagnostics = match parse.includes.as_ref().filter(|_| walk) {
        Some(config) => {
            let (config, stored) = includes::recorded(config);
            let expand = crate::Options {
                includes: Some(config),
                ..parse.clone()
            };
            let (collected, diagnostics) =
                crate::with_expanded_tree_keeping(source, &expand, keep(&mut kept, expanded), |tree| {
                    tree.map(|tree| includes::collect(tree, opts, &stored, &out))
                });
            scanned = collected;
            diagnostics
        }
        None => diagnostics,
    };
    out.extend(
        diagnostics
            .into_iter()
            .filter(|diagnostic| !data_rules::modeled_ids().contains(diagnostic.code)),
    );
    if includes {
        finish_includes(source, opts, &mut out, scanned, walk);
    }
    out
}

fn keep<'k>(
    kept: &'k mut Option<&mut Option<crate::Kept>>,
    expanded: bool,
) -> Option<crate::Keep<'k>> {
    kept.as_deref_mut()
        .map(|kept| crate::Keep { kept, expanded })
}

fn finish_includes(
    source: &str,
    opts: &LintOptions,
    out: &mut Vec<Diagnostic>,
    scanned: Option<includes::Scanned>,
    walk: bool,
) {
    // C2-N-087: a file included twice reports each parse finding once.
    let mut seen = HashSet::new();
    out.retain(|d| match (&d.file, d.pos) {
        (Some(file), Some(pos)) => seen.insert((
            file.clone(),
            pos.start_offset,
            pos.end_offset,
            d.code,
            d.message.clone(),
        )),
        _ => true,
    });
    match scanned {
        Some(scanned) => includes::finish(scanned, opts, out),
        None if walk => {}
        None => includes::scan(source, opts, out),
    }
}

/// A copy has no position, so the source-based lint model cannot see its use of a note.
/// Read the resolved copy graph of the tree lint already parsed, without calling a resolver again.
fn copied_note_uses<'a>(doc: &'a crate::ast::Document<'a>) -> HashSet<(Option<String>, u32)> {
    let mut pending = vec![V::Doc(doc)];
    let mut has_use = false;
    while let Some(node) = pending.pop() {
        if node.ty().as_str() == Some("snippet_use") {
            has_use = true;
            break;
        }
        node.each(&mut |_, child| {
            if let Some(items) = child.as_array() {
                pending.extend(items.into_iter());
            } else if child.is_container() {
                pending.push(child);
            }
        });
    }
    if !has_use {
        return HashSet::new();
    }
    let arena = crate::Arena::new();
    let owned = doc.owned();
    let mut copy = owned.in_arena(&arena);
    let mut diagnostics = Vec::new();
    let _guard = crate::expand_tree(
        &mut copy,
        &crate::Options::default(),
        &arena,
        &mut diagnostics,
    );
    let files = crate::resolve_tree_unflattened(&mut copy, &crate::Options::default(), &arena);
    let order = crate::resolve::order::Order::build_with(&copy, files.as_ref());
    order
        .notes
        .iter()
        .filter(|note| !note.refs.is_empty())
        .filter_map(|note| {
            let pos = note.node.pos()?;
            Some((
                files
                    .as_ref()
                    .and_then(|files| files.file_of_pos(pos))
                    .map(str::to_string),
                pos.start_offset,
            ))
        })
        .collect()
}

fn retain_used_notes(out: &mut Vec<Diagnostic>, used: &HashSet<(Option<String>, u32)>) {
    out.retain(|d| {
        d.code != "unused-footnote-definition"
            || !d
                .pos
                .is_some_and(|pos| used.contains(&(d.file.clone(), pos.start_offset)))
    });
}

fn lint_core<'a>(
    source: &str,
    opts: &LintOptions,
    tree: Option<V<'a>>,
    arena: &'a crate::Arena,
) -> Vec<Diagnostic> {
    let parsed = Source::new(source);
    let walk::Walk {
        ranges,
        items,
        comments,
        holders,
        values,
    } = tree.map_or_else(walk::Walk::empty, |tree| {
        walk::Walk::new(tree, arena, source)
    });
    let positions = Ranges {
        all: ranges,
        holders,
    };
    let mut out = Vec::new();
    let line_model = lines::lines(source, &positions.all);
    if tree.is_some() {
        let references: HashSet<&str> = positions
            .all
            .iter()
            .filter_map(|range| range.footnote_key)
            .collect();
        nodes::scan(source, opts, items, &references, &mut out);
    }
    if let Some(tree) = tree
        && (source.contains("{$")
            || (source.contains("{{")
                && values
                    .iter()
                    .any(|value| value.get("type").and_then(V::as_str) == Some("snippet_use"))))
    {
        snippets::scan(source, &parsed, tree, opts, &mut out);
    }
    if let Some(tree) = tree {
        out.retain(|finding| !data_rules::modeled_ids().contains(finding.code));
        let mut positions = positions;
        let mut joined = Vec::new();
        joined_rows(source, tree, &mut positions, &values, &mut joined);
        let nodes = TreeNodes {
            values: &values,
            joined,
            made: std::cell::RefCell::new(Vec::new()),
        };
        out.extend(data_rules::run(
            source,
            &parsed,
            &positions.all,
            &positions.holders,
            &nodes,
            &values,
            tree,
            &line_model,
            opts,
        ));
    }
    plus::scan(&parsed, opts, &mut out);
    semantic_names::scan(source, &parsed, opts, &values, &mut out);
    out.sort_by_key(|d| d.pos.map_or(0, |p| p.start_offset));
    controls::filter(source, out, &comments)
}

/// Drops every finding that a later finding of the same code at `replacing`
/// overlaps: one pass in place of a scan of all findings per emit.
fn drop_replaced(output: &mut Vec<Diagnostic>, replacing: &[usize]) {
    let mut later: HashMap<&'static str, Vec<(u32, u32, usize)>> = HashMap::new();
    for &at in replacing {
        if let Some(finding) = output.get(at)
            && let Some(pos) = finding.pos
        {
            later
                .entry(finding.code)
                .or_default()
                .push((pos.start_offset, pos.end_offset, at));
        }
    }
    if later.is_empty() {
        return;
    }
    let mut dropped = vec![false; output.len()];
    for (code, mut spans) in later {
        // A Fenwick tree over the starts of the replacing findings holds the
        // furthest end; filled from the last finding back, a query sees only later ones.
        let mut starts: Vec<u32> = spans.iter().map(|span| span.0).collect();
        starts.sort_unstable();
        starts.dedup();
        let mut furthest = vec![0u32; starts.len() + 1];
        spans.sort_unstable_by_key(|span| span.2);
        let mut spans = spans.into_iter().rev().peekable();
        for (at, finding) in output.iter().enumerate().rev() {
            if finding.code == code
                && let Some(pos) = finding.pos
            {
                let mut slot = starts.partition_point(|start| *start < pos.end_offset);
                while slot > 0 {
                    if furthest
                        .get(slot)
                        .is_some_and(|end| *end > pos.start_offset)
                    {
                        if let Some(flag) = dropped.get_mut(at) {
                            *flag = true;
                        }
                        break;
                    }
                    slot &= slot - 1;
                }
            }
            while let Some((start, end, _)) = spans.next_if(|span| span.2 == at) {
                let mut slot = starts.partition_point(|s| *s < start) + 1;
                while let Some(slot_end) = furthest.get_mut(slot) {
                    *slot_end = (*slot_end).max(end);
                    slot += slot & slot.wrapping_neg();
                }
            }
        }
    }
    let mut flags = dropped.into_iter();
    output.retain(|_| !flags.next().unwrap_or(false));
}

/// The node ranges and the holders their `children` lists belong to.
struct Ranges<'a> {
    all: Vec<Range<'a>>,
    holders: Vec<Holder>,
}

#[allow(clippy::struct_excessive_bools)] // Independent facts of a node, read by separate rules.
struct Range<'a> {
    start: usize,
    end: usize,
    path: LazyPath<'a>,
    kind: &'a str,
    start_line: usize,
    end_line: usize,
    has_attrs: bool,
    /// C2-A-027: `{:fr}` is lifted into `lang` or `dir` and leaves `attrs` unset.
    lifted_attrs: bool,
    footnote_key: Option<&'a str>,
    /// A comment written as a block.
    form_block: bool,
    /// A paragraph whose only child is an image.
    image_line: bool,
    /// The holder whose `children` hold this node; `None` for the document's own children.
    holder: Option<u32>,
    /// The node's index in its `children` list.
    index: u32,
    /// The range of the item before it in the same `children` list.
    prev: Option<u32>,
    /// A table row or cell without `pos` that a continuation row joined, placed by its source layout
    /// entry for the data rules (C2-W-150).
    joined: bool,
}

/// A node that holds `children`: its range, if it has one, and the holder that holds it.
struct Holder {
    range: Option<u32>,
    up: Option<u32>,
    /// The index of its node in the `children` list that holds it.
    index: Option<u32>,
    /// The `title` list of its range's node: inline content whose leaf is that node, as carve-js reads it.
    title: bool,
}

/// A node's pointer, written out only when a rule reads it.
struct LazyPath<'a> {
    node: Option<&'a walk::PathNode<'a>>,
    /// The pointer text, built on first use by the data rules.
    text: OnceCell<String>,
}

impl LazyPath<'_> {
    fn len(&self) -> usize {
        self.node.map_or(0, |node| node.len)
    }

    /// Whether this is the document's own path, without building the text.
    const fn is_empty(&self) -> bool {
        self.node.is_none()
    }

    fn as_str(&self) -> &str {
        self.text.get_or_init(|| self.text())
    }

    fn text(&self) -> String {
        walk::path_text(self.node)
    }
}

impl PartialEq<&str> for LazyPath<'_> {
    fn eq(&self, other: &&str) -> bool {
        self.len() == other.len() && self.text() == *other
    }
}

/// The tree nodes of the ranges, the rows and cells of `joined_rows` after those of the walk, and the values
/// the data rules have stepped into, by handle.
struct TreeNodes<'v, 't> {
    values: &'v [V<'t>],
    joined: Vec<V<'t>>,
    made: std::cell::RefCell<Vec<V<'t>>>,
}

impl<'t> TreeNodes<'_, 't> {
    fn handle(&self, node: V<'t>) -> Option<u32> {
        let mut made = self.made.borrow_mut();
        made.push(node);
        u32::try_from(made.len() - 1).ok()
    }
}

impl data_model::NodeTree for TreeNodes<'_, '_> {
    fn root(&self, range: u32) -> Option<u32> {
        let at = range as usize;
        let node = self
            .values
            .get(at)
            .or_else(|| self.joined.get(at.wrapping_sub(self.values.len())))
            .copied()
            .filter(|node| node.is_object())?;
        self.handle(node)
    }

    fn step(&self, node: u32, step: data_model::Step) -> data_model::Leaf<'_> {
        use data_model::Leaf;
        let Some(value) = self.made.borrow().get(node as usize).copied() else {
            return Leaf::Absent;
        };
        let found = match step {
            data_model::Step::Key(key) => value.get(key),
            data_model::Step::Index(index) => value.as_array().and_then(|items| items.get(index)),
        };
        let Some(found) = found.filter(|found| !found.is_null()) else {
            return Leaf::Absent;
        };
        if let Some(text) = found.as_str() {
            Leaf::Str(text)
        } else if let Some(b) = found.as_bool() {
            Leaf::Bool(b)
        } else if found.is_number() {
            Leaf::Num(found.as_i64().unwrap_or(0))
        } else {
            self.handle(found).map_or(Leaf::Absent, Leaf::Node)
        }
    }

    fn len(&self, node: u32) -> Option<usize> {
        let value = self.made.borrow().get(node as usize).copied()?;
        value.as_array().map(crate::view::Arr::len)
    }
}

/// C2-W-150: a table row or cell that a continuation row joined omits `pos` (C2-A-158) and still has
/// a block record, placed where its source layout entry is, as carve-js places every block without
/// `pos` (carve#7117).
fn joined_rows<'t>(
    source: &str,
    tree: V<'_>,
    positions: &mut Ranges<'_>,
    values: &[V<'t>],
    joined: &mut Vec<V<'t>>,
) {
    let rows = pos_less_rows(&positions.all, values);
    if rows.is_empty() {
        return;
    }
    // Only a block of a table the layout walk reaches has a span.
    let scanned = crate::api::layout::ScannedTables::new(source);
    let mut spans: HashMap<usize, HashMap<SpanKey, (usize, usize)>> = HashMap::new();
    for &(table, ..) in &rows {
        spans
            .entry(table)
            .or_insert_with(|| match (positions.all.get(table), values.get(table)) {
                (Some(range), Some(&value)) if layout_reaches(tree, range.path.node) => {
                    layout_spans(source, &scanned, value, range)
                }
                _ => HashMap::new(),
            });
    }
    let breaks: Vec<usize> = memchr_lines(source);
    let line_of = |at: usize| breaks.partition_point(|&brk| brk < at) + 1;
    let mut index = JoinIndex::new(positions);
    for (table, group, row_at, row) in rows {
        let (Some(range), Some(table_spans)) = (positions.all.get(table), spans.get(&table)) else {
            continue;
        };
        let group_path = format!("{}/children/{group}", range.path.as_str());
        let (Some(&parent), Ok(at)) =
            (index.groups.get(group_path.as_str()), u32::try_from(row_at))
        else {
            continue;
        };
        let place = Place {
            path: format!("{group_path}/children/{row_at}"),
            key: (group, row_at),
            spans: table_spans,
            line_of: &line_of,
        };
        let Some(holder) = index.row_holder(positions, &place, (parent, at), row, joined) else {
            continue;
        };
        index.place_cells(positions, &place, holder, row, joined);
    }
}

/// Where `joined_rows` places the blocks of one row: the row's path and its table's layout spans.
struct Place<'p, L: Fn(usize) -> usize> {
    path: String,
    /// The indexes of the row's group and of the row in it.
    key: (usize, usize),
    spans: &'p HashMap<SpanKey, (usize, usize)>,
    line_of: &'p L,
}

/// The start and end of each layout entry of a table, by group, row and (for a cell) column: its
/// rows with continuation lines and its joined cells.
fn layout_spans(
    source: &str,
    scanned: &crate::api::layout::ScannedTables,
    table: V<'_>,
    range: &Range<'_>,
) -> HashMap<SpanKey, (usize, usize)> {
    crate::api::layout::table_entries(source, scanned, table, range.start, range.end)
        .into_iter()
        .map(|entry| {
            (
                (entry.group, entry.row, entry.column),
                (entry.start, entry.end),
            )
        })
        .collect()
}

/// A layout entry of a table: its group, row and (for a cell) column.
type SpanKey = (usize, usize, Option<usize>);

/// Whether the layout walk (`api::layout`) reaches the node at `path`: it descends only through
/// the `title`, `children` and `caption` slots of typed nodes, and not into an include's children.
fn layout_reaches(tree: V<'_>, path: Option<&walk::PathNode<'_>>) -> bool {
    let mut segments = Vec::new();
    let mut at = path;
    while let Some(node) = at {
        segments.push(&node.segment);
        at = node.previous;
    }
    let mut node = tree;
    let mut steps = segments.into_iter().rev();
    while let Some(segment) = steps.next() {
        let Some(ty) = node.ty().as_str() else {
            return false;
        };
        let walk::Segment::Key(slot) = segment else {
            return false;
        };
        if !matches!(*slot, "title" | "children" | "caption")
            || ty == "include" && *slot == "children"
        {
            return false;
        }
        let Some(value) = node.get(slot) else {
            return false;
        };
        node = if let Some(items) = value.as_array() {
            let Some(walk::Segment::Index(index)) = steps.next() else {
                return false;
            };
            let Some(item) = items.get(*index) else {
                return false;
            };
            item
        } else if value.is_object() {
            value
        } else {
            return false;
        };
    }
    node.ty().as_str().is_some()
}

/// The offsets of the line breaks of a source.
fn memchr_lines(source: &str) -> Vec<usize> {
    source
        .bytes()
        .enumerate()
        .filter_map(|(at, byte)| (byte == b'\n').then_some(at))
        .collect()
}

/// What `joined_rows` looks up, indexed once per call.
struct JoinIndex {
    /// The holder of the children of each table group, by the group's path.
    groups: HashMap<String, u32>,
    /// The range of each item of a `children` list, by holder and index.
    siblings: HashMap<(u32, u32), usize>,
    /// The holder of the children of a node without a range, by the holder above it and its index.
    unranged: HashMap<(u32, u32), u32>,
    /// The holder of the children of a range, by the range.
    holder_of: HashMap<u32, u32>,
}

impl JoinIndex {
    fn new(positions: &Ranges<'_>) -> Self {
        let mut holder_of = HashMap::new();
        let mut unranged = HashMap::new();
        for (at, holder) in positions.holders.iter().enumerate() {
            let Ok(at) = u32::try_from(at) else {
                break;
            };
            match (holder.range, holder.up, holder.index) {
                (Some(range), ..) => {
                    holder_of.insert(range, at);
                }
                (None, Some(up), Some(index)) => {
                    unranged.insert((up, index), at);
                }
                _ => {}
            }
        }
        let mut groups = HashMap::new();
        let mut siblings = HashMap::new();
        for (at, range) in positions.all.iter().enumerate() {
            let Ok(own) = u32::try_from(at) else {
                break;
            };
            if let Some(parent) = range.holder {
                siblings.insert((parent, range.index), at);
            }
            if matches!(range.kind, "table_head" | "table_body" | "table_foot")
                && let Some(&holder) = holder_of.get(&own)
            {
                groups.insert(range.path.as_str().to_owned(), holder);
            }
        }
        Self {
            groups,
            siblings,
            unranged,
            holder_of,
        }
    }

    /// The holder of a row's cells; a row without `pos` gets its range first, where its layout
    /// entry places it.
    fn row_holder<'t, L: Fn(usize) -> usize>(
        &mut self,
        positions: &mut Ranges<'_>,
        place: &Place<'_, L>,
        (parent, at): (u32, u32),
        row: V<'t>,
        joined: &mut Vec<V<'t>>,
    ) -> Option<u32> {
        if row.pos().is_some() {
            let range = self.siblings.get(&(parent, at))?;
            return self.holder_of.get(&u32::try_from(*range).ok()?).copied();
        }
        let holder = self.unranged.get(&(parent, at)).copied();
        if let Some(&span) = place.spans.get(&(place.key.0, place.key.1, None)) {
            let made = self.place(
                positions,
                place.path.clone(),
                "table_row",
                span,
                (parent, at),
                place.line_of,
            )?;
            joined.push(row);
            if let Some(entry) = holder.and_then(|at| positions.holders.get_mut(at as usize)) {
                entry.range = Some(made);
            }
        }
        holder
    }

    /// The ranges of the cells of a row that have no `pos` and a layout entry.
    fn place_cells<'t, L: Fn(usize) -> usize>(
        &mut self,
        positions: &mut Ranges<'_>,
        place: &Place<'_, L>,
        holder: u32,
        row: V<'t>,
        joined: &mut Vec<V<'t>>,
    ) {
        let cells = row.at("children");
        for (column, cell) in cells
            .as_array()
            .into_iter()
            .flat_map(crate::view::Arr::iter)
            .enumerate()
        {
            let (None, Some(&span), Ok(at)) = (
                cell.pos(),
                place.spans.get(&(place.key.0, place.key.1, Some(column))),
                u32::try_from(column),
            ) else {
                continue;
            };
            let path = format!("{}/children/{column}", place.path);
            let column = at;
            let cell_holder = self.unranged.get(&(holder, column)).copied();
            let Some(made) = self.place(
                positions,
                path,
                "table_cell",
                span,
                (holder, column),
                place.line_of,
            ) else {
                continue;
            };
            joined.push(cell);
            if let Some(entry) = cell_holder.and_then(|at| positions.holders.get_mut(at as usize)) {
                entry.range = Some(made);
            }
        }
    }

    /// Adds the range of a block without `pos` at `path`, item `at` of the children of `parent`, and
    /// links it to its siblings; the new range's index.
    fn place(
        &mut self,
        positions: &mut Ranges<'_>,
        path: String,
        kind: &'static str,
        (start, end): (usize, usize),
        (parent, at): (u32, u32),
        line_of: &impl Fn(usize) -> usize,
    ) -> Option<u32> {
        let made = u32::try_from(positions.all.len()).ok()?;
        let prev = at
            .checked_sub(1)
            .and_then(|before| self.siblings.get(&(parent, before)).copied())
            .and_then(|before| u32::try_from(before).ok());
        let next = self.siblings.get(&(parent, at + 1)).copied();
        let text = OnceCell::new();
        let _ = text.set(path);
        positions.all.push(Range {
            start,
            end,
            path: LazyPath { node: None, text },
            kind,
            start_line: line_of(start),
            end_line: line_of(end.saturating_sub(1).max(start)),
            has_attrs: false,
            lifted_attrs: false,
            footnote_key: None,
            form_block: false,
            image_line: false,
            holder: Some(parent),
            index: at,
            prev,
            joined: true,
        });
        self.siblings.insert((parent, at), made as usize);
        if let Some(next) = next.and_then(|after| positions.all.get_mut(after)) {
            next.prev = Some(made);
        }
        Some(made)
    }
}

/// The table rows without `pos` or with a cell without one: the table's range, the group and row
/// indexes, and the row.
fn pos_less_rows<'t>(ranges: &[Range<'_>], values: &[V<'t>]) -> Vec<(usize, usize, usize, V<'t>)> {
    let mut rows = Vec::new();
    for (table, (range, value)) in ranges.iter().zip(values).enumerate() {
        if range.kind != "table" {
            continue;
        }
        let groups = value.at("children");
        let groups = groups
            .as_array()
            .into_iter()
            .flat_map(crate::view::Arr::iter);
        for (group, rows_of) in groups.enumerate() {
            let list = rows_of.at("children");
            let list = list.as_array().into_iter().flat_map(crate::view::Arr::iter);
            for (index, row) in list.enumerate() {
                if row.ty() == "table_row"
                    && (row.pos().is_none()
                        || row
                            .at("children")
                            .as_array()
                            .is_some_and(|cells| cells.iter().any(|cell| cell.pos().is_none())))
                {
                    rows.push((table, group, index, row));
                }
            }
        }
    }
    rows
}

/// Records item `at` of a `children` list, made as range `made`, as the previous sibling of item `at + 1`.
fn link_prev(slot: &mut Option<(u32, u32)>, at: u32, made: u32, out: &mut [Range<'_>]) {
    if let Some((later, range)) = *slot
        && later == at + 1
        && let Some(next) = out.get_mut(range as usize)
    {
        next.prev = Some(made);
    }
    *slot = Some((at, made));
}

#[cfg(test)]
mod tests {
    use super::{Diagnostic, LintOptions, drop_replaced, walk};
    use crate::ast::Pos;
    use crate::include::{Cause, Includes};
    use std::sync::Arc;

    #[test]
    fn configured_resolver_without_include_opener_parses_once() {
        let options = LintOptions {
            includes: Some(Includes::new(Arc::new(|_| Err(Cause::NotFound)))),
            ..LintOptions::default()
        };
        crate::PREPARE_COUNT.with(|count| count.set(0));
        let _ = super::lint("| a | b |\n", &options);
        crate::PREPARE_COUNT.with(|count| assert_eq!(count.get(), 1));
    }

    #[test]
    fn a_file_included_at_many_sites_is_expanded_once_and_linted_once() {
        let options = LintOptions {
            includes: Some(Includes::new(Arc::new(|request| {
                (request.path == "p.crv")
                    .then(|| (b"Leaf [x](#nope).\n".to_vec(), "p.crv".to_string()))
                    .ok_or(Cause::NotFound)
            }))),
            ..LintOptions::default()
        };
        let mut counts = Vec::new();
        for sites in [1, 16] {
            let source = "{{ p.crv }}\n\n".repeat(sites);
            crate::PREPARE_COUNT.with(|count| count.set(0));
            let found = super::lint(&source, &options);
            counts.push(crate::PREPARE_COUNT.with(std::cell::Cell::get));
            let links: Vec<_> = found
                .iter()
                .filter(|d| d.code == "broken-fragment-link")
                .map(|d| {
                    let sites: Vec<_> = d.included_by.iter().map(|s| s.start_offset).collect();
                    (d.file.as_deref(), sites)
                })
                .collect();
            assert_eq!(links, [(Some("p.crv"), vec![0])], "{sites} sites");
        }
        assert!(
            counts.windows(2).all(|pair| pair.first() == pair.last()),
            "prepare calls per site count: {counts:?}"
        );
    }

    #[test]
    fn data_walk_does_not_prepare_hand_records_for_clean_tables_at_scale() {
        for rows in [32, 512] {
            let source = format!("|= A |= B |\n{}", "| a | b |\n".repeat(rows));
            let opts = crate::Options::default();
            crate::with_lint_tree(&source, &opts, &opts, true, |tree, arena| {
                let checked = tree.map(|tree| {
                    let walk = walk::Walk::new(tree, arena, &source);
                    assert!(
                        walk.items.is_empty(),
                        "{rows} rows prepared hand-node items: {:?}",
                        walk.items
                            .iter()
                            .map(|item| item.node.ty().as_str().unwrap_or("").to_string())
                            .collect::<Vec<_>>()
                    );
                });
                assert!(checked.is_some(), "parsed table");
            });
        }
    }

    fn finding(code: &'static str, start: u32, end: u32) -> Diagnostic {
        let pos = Pos {
            start_offset: start,
            end_offset: end,
            ..Pos::default()
        };
        Diagnostic::new(code, &[], None, Some(pos))
    }

    /// The one-pass filter keeps exactly what a `retain` before each replacing push kept.
    #[test]
    fn drop_replaced_matches_retain_per_emit() {
        let mut seed = 7u64;
        let mut next = |bound: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            u32::try_from((seed >> 33) % bound).unwrap_or(0)
        };
        for _ in 0..500 {
            let mut expected: Vec<Diagnostic> = Vec::new();
            let mut output: Vec<Diagnostic> = Vec::new();
            let mut replacing = Vec::new();
            for _ in 0..next(40) {
                let code = match next(3) {
                    0 => "a",
                    1 => "b",
                    _ => "c",
                };
                let start = next(60);
                let item = finding(code, start, start + next(6));
                if next(4) == 0 {
                    expected.push(item.clone());
                } else {
                    let pos = item.pos.unwrap_or_default();
                    expected.retain(|d| {
                        !(d.code == code
                            && d.pos.is_some_and(|p| {
                                p.start_offset < pos.end_offset && pos.start_offset < p.end_offset
                            }))
                    });
                    expected.push(item.clone());
                    replacing.push(output.len());
                }
                output.push(item);
            }
            drop_replaced(&mut output, &replacing);
            assert_eq!(output, expected);
        }
    }
}
