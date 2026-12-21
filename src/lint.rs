//! Source lint under C2-W-103 to C2-W-109.

use crate::diagnostic::Diagnostic;
use crate::option_names::option_names;
use crate::source::Source;
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

mod braced;
mod controls;
mod copied_notes;
mod data_attrs;
mod data_model;
#[cfg(any(test, carve_internal, feature = "fs"))]
mod fix_heading_ids;
#[cfg(any(test, carve_internal, feature = "fs"))]
#[doc(hidden)]
pub use fix_heading_ids::apply as fix_heading_ids;
pub(crate) mod data_rules;
mod data_runtime;
mod entry_order;
mod includes;
mod lines;
mod nodes;
mod pairs;
mod plus;
mod semantic_names;
mod typed_extensions;
// The command line (fs feature) and the conformance tests call it.
#[cfg(any(test, carve_internal, feature = "fs"))]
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
    /// A rule id mapped to its setting; a rule left out keeps its catalog default.
    pub rules: HashMap<String, RuleSetting>,
    /// The platforms whose rules run (C2-W-109).
    pub platforms: Vec<Platform>,
    /// Turns on the migration notices, the rules whose default is `upgrade` (C2-W-156).
    pub upgrade: bool,
    /// Registered extensions that may contribute generated IDs.
    pub extensions: Vec<crate::api::LintExtension>,
    /// Include expansion for lint of an entry document (C2-N-085).
    pub includes: Option<crate::include::Includes>,
}

/// The setting of one lint rule in [`LintOptions::rules`] (C2-W-109).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RuleSetting {
    /// `on`.
    On,
    /// `off`.
    Off,
}

option_names!(RuleSetting, "rules", On => "on", Off => "off");

/// A platform of [`LintOptions::platforms`], a value of `platforms` in
/// `data/options.json` (C2-W-109).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Platform {
    /// `github`: turns on the `platform-` rules.
    Github,
}

option_names!(Platform, "platforms", Github => "github");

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
    if code.starts_with("platform-") && !opts.platforms.contains(&Platform::Github) {
        return false;
    }
    opts.rules.get(code).map_or(
        match row.default {
            RowDefault::On => true,
            RowDefault::Off => false,
            RowDefault::Upgrade => opts.upgrade,
        },
        |setting| *setting == RuleSetting::On,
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
#[cfg(any(test, carve_internal))]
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
    let parse = crate::RenderOptions {
        includes: opts.includes.clone().filter(|_| includes),
        heading_ids: opts.heading_ids,
        ..crate::RenderOptions::default()
    };
    // The include walk reads the tree of the expansion that reports the parse findings, when
    // that is the tree a default render expands.
    let walk = includes && opts.heading_ids == crate::options::HeadingIds::default();
    let entry = crate::RenderOptions {
        heading_ids: opts.heading_ids,
        ..crate::RenderOptions::default()
    };
    let declared = std::cell::OnceCell::new();
    let mut kept = kept;
    let expanded = opts.includes.is_some() && !includes;
    let (mut out, diagnostics) = crate::with_lint_tree_keeping(
        source,
        &entry,
        &parse,
        !includes || walk,
        if walk {
            None
        } else {
            crate::Keep::of_slot(&mut kept, expanded)
        },
        &opts.extensions,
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
                let used = copied_notes::uses(doc);
                copied_notes::retain_used(&mut found, &used);
            }
            found
        },
    );
    let mut scanned = None;
    let diagnostics = match parse.includes.as_ref().filter(|_| walk) {
        Some(config) => {
            let (config, stored) = includes::recorded(config);
            let expand = crate::RenderOptions {
                includes: Some(config),
                ..parse.clone()
            };
            let (collected, diagnostics) = crate::with_expanded_tree_keeping(
                source,
                &expand,
                crate::Keep::of_slot(&mut kept, expanded),
                &opts.extensions,
                |tree| tree.map(|tree| includes::collect(tree, opts, &stored, &out)),
            );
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
    entry_order::sort(&mut out);
    out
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

/// A heading policy changes generated ids but not the extension claims.
fn with_heading_tree<R>(
    source: &str,
    options: &LintOptions,
    read: impl for<'t> FnOnce(Option<V<'t>>, &'t crate::Arena) -> R,
) -> R {
    let opts = crate::RenderOptions {
        heading_ids: options.heading_ids,
        ..crate::RenderOptions::default()
    };
    if options.extensions.is_empty() {
        crate::with_lint_tree(source, &opts, &opts, true, read).0
    } else {
        crate::with_lint_tree_keeping(source, &opts, &opts, true, None, &options.extensions, read).0
    }
}

fn lint_core<'a>(
    source: &str,
    opts: &LintOptions,
    tree: Option<V<'a>>,
    arena: &'a crate::Arena,
) -> Vec<Diagnostic> {
    let parsed = Source::original_text(source);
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
        if !opts.extensions.is_empty() {
            prefer_slot_paths(&mut out, &values, &positions.all);
        }
    }
    plus::scan(&parsed, opts, &mut out);
    semantic_names::scan(source, &parsed, opts, &values, &mut out);
    out.sort_by_key(|d| d.pos.map_or(0, |p| p.start_offset));
    controls::filter(source, out, &comments)
}

/// C2-X-032: only the selected copy carries resolution results.
fn resolved_reference(value: &V<'_>) -> Option<(u32, u32)> {
    use crate::ast::Node;
    let V::Node(node) = value else { return None };
    match node {
        Node::Link(link) if link.href.is_some() => {}
        Node::Image(image) if image.src.is_some() => {}
        Node::Xref(xref) if xref.href.is_some() => {}
        Node::FootnoteRef(note) if note.number.is_some() => {}
        _ => return None,
    }
    let pos = node.pos()?;
    Some((pos.start_offset, pos.end_offset))
}

/// C2-W-157: findings in copied content belong to its source slot or
/// children. A title that exists only in a fallback keeps that path.
fn prefer_slot_paths(out: &mut Vec<Diagnostic>, values: &[V<'_>], ranges: &[Range<'_>]) {
    if out.is_empty() {
        return;
    }
    let resolved: HashSet<_> = values.iter().filter_map(resolved_reference).collect();
    prefer_authored_paths(out, ranges);
    let mut seen = HashSet::new();
    out.retain(|entry| {
        let Some(pos) = entry.pos else { return true };
        let span = (pos.start_offset, pos.end_offset);
        if matches!(entry.code, "unresolved-reference-link" | "unresolved-footnote" | "broken-crossref")
            && resolved.contains(&span)
        {
            return false;
        }
        entry.path.is_none() || seen.insert((entry.code, span, entry.message.clone()))
    });
}

/// A resolved copy may be the only one with a finding. Select owners
/// from the positioned source nodes, independently of rule output.
fn prefer_authored_paths(out: &mut [Diagnostic], ranges: &[Range<'_>]) {
    if !out.iter().filter_map(|d| d.path.as_deref()).any(|p| p.contains("/fallback/")) {
        return;
    }
    let mut best = HashMap::new();
    let mut copied = Vec::new();
    for range in ranges {
        let path = range.path.as_str();
        let depth = path.split('/').filter(|part| *part == "fallback").count();
        let key = (range.kind, range.start, range.end);
        let owner = best.entry(key).or_insert((depth, path));
        if depth < owner.0 {
            *owner = (depth, path);
        }
        if depth > 0 {
            copied.push((path, key));
        }
    }
    let aliases: HashMap<_,_> = copied.into_iter().filter_map(|(path, key)| {
        let (_, target) = best.get(&key)?;
        (path != *target).then_some((path, *target))
    }).collect();
    for entry in out {
        if let Some(path) = entry.path.as_deref().and_then(|path| aliases.get(path)) {
            entry.path = Some((*path).to_owned());
        }
    }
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
    /// A title wrapper borrows its inline span but occupies no physical line.
    synthetic: bool,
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
            data_model::Step::Key("caption") => match value {
                V::Node(node) => crate::resolve::order::caption_of(node).map(V::Node),
                _ => value.get("caption"),
            },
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

mod joined;
use joined::joined_rows;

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
                ((request.path == "p.crv")
                    .then(|| (b"Leaf [x](#nope).\n".to_vec(), "p.crv".to_string()))
                    .ok_or(Cause::NotFound))
                .map(|(text, id)| crate::include::IncludeAnswer::new(text, id))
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
            let opts = crate::RenderOptions::default();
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
