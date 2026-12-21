//! The write entry points: a value, view or tree in, source and losses out,
//! with the fallback rounds of C2-W-003.

use super::Value;
#[cfg(test)]
use super::WRITTEN_BLOCKS;
use super::inline::InlineEdges;
use super::node::children;
use super::state::Writer;
use super::typed::report_nested_empty_captions;
use super::{
    Coalesced, JsonFacts, Pool, Settings, TEXT_AT, captions, coalesce_plain_text, controls, facts,
    flatten, format_tree, has_loss, in_document_order, joined_code_losses, located, loss_entry,
    markers, node, pairs, parse_in_scope, parse_plain, read_abbreviations, reference_href,
    repair_budget, replace_attribute_lines, spans, state, table, trim, write_document,
    written_estimate,
};
use crate::api::Entry;
use crate::ast::NodeKind;
use crate::shared_value::Value as Imp;
use crate::view::V;
use crate::write::node::kind;
use std::collections::{HashMap, HashSet};

/// Writes the tree `doc` (its JSON value, read and checked).
#[must_use]
pub fn write_value(doc: &Value, settings: &Settings) -> (String, Vec<Entry>) {
    let (source, entries) = write_value_with(doc, settings, JsonFacts::of(doc));
    (source, report_nested_empty_captions(V::Json(doc), entries))
}

/// The view used for emission, with paths from before C2-W-151 trimming.
pub(super) struct WrittenLines<'a, 't> {
    pub doc: V<'t>,
    pub trimmed: Option<&'a trim::PathMap>,
    pub joined: &'a Coalesced,
}

/// C2-W-117: each original text value changed by a losing joined run keeps
/// its own field entry, even when the joined write emitted only one.
pub(super) fn joined_value_losses(
    doc: V<'_>,
    lines: &WrittenLines<'_, '_>,
    losses: &[Entry],
    settings: &Settings,
) -> Vec<Entry> {
    let fields: std::collections::HashMap<&str, &Entry> = losses
        .iter()
        .filter(|entry| entry.code == "field-unspellable")
        .filter_map(|entry| {
            let path = entry.path.as_deref()?;
            Some((path.split_once(TEXT_AT).map_or(path, |(p, _)| p), entry))
        })
        .collect();
    if fields.is_empty() {
        return Vec::new();
    }
    let openers = hard_break_openers(settings);
    let edges = lines.inline_edges(doc, losses, settings);
    let mut additional = Vec::new();
    let joined = lines.joined;
    for parent in joined.kept.keys() {
        let Some(nodes) = node::pointer(doc, parent).and_then(V::as_array) else {
            continue;
        };
        // C2-A-040: leading whitespace belongs to the whole run. Once a
        // nonblank survives, blanks in later pieces are interior or C2-W-151
        // line-end blanks. A newline still changes its own supplied value.
        let (mut leading, nodes) = line_nodes(doc, parent, nodes);
        let comments = std::cell::LazyCell::new(|| comment_blanks(nodes, &edges));
        let form = std::cell::LazyCell::new(|| break_form(doc, parent, &openers));
        for (index, piece) in nodes.iter().enumerate() {
            if kind(piece) != NodeKind::Text {
                leading = starts_line_after(piece, leading, &edges);
                continue;
            }
            let path = format!("{parent}/{index}");
            let offset = joined.offsets.get(&path);
            let value = node::text(piece);
            let lost_prefix = leading && value.starts_with([' ', '\t']);
            leading = text_line_start(value, leading) && !super::inline::text_suffix(piece);
            let Some(&offset) = offset else { continue };
            let lost_break = comments.contains(&index)
                || value.contains('\n')
                || lines.loses_cr(&path, offset, value, nodes.get(index + 1), &form, &edges);
            if !(lost_prefix || lost_break) {
                continue;
            }
            let field = format!("{path}/value");
            if let Some(loss) = fields.get(joined.forward(&field).as_str()) {
                let mut entry = (*loss).clone();
                entry.path = Some(field);
                additional.push(entry);
            }
        }
    }
    additional
}

fn hard_break_openers(settings: &Settings) -> HashMap<&str, bool> {
    settings
        .layout
        .iter()
        .flatten()
        .filter_map(|e| {
            e.facts
                .hard_break_opener
                .map(|bare| (e.path.as_str(), bare))
        })
        .collect()
}

// A line comment consumes the preceding blanks across joined pieces.
fn comment_blanks(nodes: crate::view::Arr<'_>, edges: &InlineEdges) -> HashSet<usize> {
    let mut blanks = HashSet::new();
    let mut before_comment = false;
    for index in (0..nodes.len()).rev() {
        let Some(n) = nodes.get(index) else { continue };
        if before_comment
            && kind(n) == NodeKind::Text
            && !super::inline::text_suffix(n)
            && node::text(n).ends_with([' ', '\t'])
        {
            blanks.insert(index);
        }
        before_comment = comment_follows(n, before_comment, edges);
    }
    blanks
}

fn comment_follows(node: V<'_>, following: bool, edges: &InlineEdges) -> bool {
    if let Some(items) = edges.transparent_children(node) {
        return items.iter().rev().fold(following, |state, child| {
            comment_follows(child, state, edges)
        });
    }
    match kind(node) {
        NodeKind::Text => {
            following
                && !super::inline::text_suffix(node)
                && node::text(node).trim_matches([' ', '\t']).is_empty()
        }
        NodeKind::Comment => node::s(node, "form") == Some("line"),
        _ => following && super::inline::empty_pair(node),
    }
}

fn text_line_start(value: &str, leading: bool) -> bool {
    value.rsplit_once('\n').map_or_else(
        || leading && value.trim_matches([' ', '\t']).is_empty(),
        |(_, suffix)| suffix.trim_matches([' ', '\t']).is_empty(),
    )
}

fn starts_line_after(piece: V<'_>, leading: bool, edges: &InlineEdges) -> bool {
    if let Some(items) = edges.transparent_children(piece) {
        return items.iter().fold(leading, |start, child| {
            starts_line_after(child, start, edges)
        });
    }
    match kind(piece) {
        NodeKind::Text => {
            text_line_start(node::text(piece), leading) && !super::inline::text_suffix(piece)
        }
        _ if super::inline::empty_pair(piece) => leading,
        _ => node::is_break(Some(piece)),
    }
}

fn line_nodes<'a>(
    doc: V<'_>,
    parent: &str,
    nodes: crate::view::Arr<'a>,
) -> (bool, crate::view::Arr<'a>) {
    let owner = parent
        .strip_suffix("/children")
        .and_then(|path| node::pointer(doc, path));
    let inline = if owner.is_some_and(|n| kind(n) == NodeKind::Line) {
        node::line_inlines(nodes)
    } else {
        nodes
    };
    (owner.is_some_and(holds_line), inline)
}

fn holds_line(owner: V<'_>) -> bool {
    matches!(
        kind(owner),
        NodeKind::Paragraph
            | NodeKind::Heading
            | NodeKind::DefinitionTerm
            | NodeKind::CellParagraph
            | NodeKind::Line
            | NodeKind::CitationDefinition
    )
}

impl WrittenLines<'_, '_> {
    // C2-X-023: inline_extension records a node loss when it selects
    // the fallback. Index both views once, before loss paths are remapped.
    fn inline_edges(&self, original: V<'_>, losses: &[Entry], settings: &Settings) -> InlineEdges {
        let mut edges = InlineEdges::default();
        if settings.extensions.is_empty() {
            return edges;
        }
        for path in losses
            .iter()
            .filter(|entry| entry.code == "structure-unspellable")
            .filter_map(|entry| entry.path.as_deref())
        {
            let Some(node) = node::pointer(original, &self.joined.remap(path))
                .filter(|n| kind(*n) == NodeKind::InlineExtension)
            else {
                continue;
            };
            edges.rejected.insert(node::id(node));
            let mapped = self.trimmed.and_then(|paths| paths.forward(path));
            if let Some(written) = node::pointer(self.doc, mapped.as_deref().unwrap_or(path)) {
                edges.rejected.insert(node::id(written));
            }
        }
        edges
    }

    // A CR changes only when its next written byte is LF. Work in the
    // normalized view so an empty child joined to a trimmed blank is gone.
    fn loses_cr(
        &self,
        path: &str,
        offset: usize,
        value: &str,
        next: Option<V<'_>>,
        form: &std::cell::LazyCell<BreakForm, impl FnOnce() -> BreakForm>,
        edges: &InlineEdges,
    ) -> bool {
        let end = value.trim_end_matches([' ', '\t']);
        if !end.ends_with('\r') || **form == BreakForm::Cell {
            return false;
        }
        // Ordinary adjacent pieces are still in this run. A following
        // nonblank byte cannot be removed by line-end trimming.
        if let Some(next) = next.filter(|n| kind(*n) == NodeKind::Text)
            && let Some(byte) = node::text(next).as_bytes().first()
            && !matches!(byte, b' ' | b'\t')
        {
            return *byte == b'\n' && end.len() == value.len();
        }
        let joined = self.joined.forward(path);
        let written;
        let path = if let Some(paths) = self.trimmed {
            let Some(mapped) = paths.forward(&joined) else {
                return false;
            };
            written = mapped;
            written.as_str()
        } else {
            joined.as_str()
        };
        let Some(node) = node::pointer(self.doc, path) else {
            return false;
        };
        let rest = node::text(node)
            .get(offset + end.len()..)
            .unwrap_or_default();
        if rest.starts_with('\n') {
            return true;
        }
        if !rest.is_empty() {
            // write_content trims the last text after line_inlines has
            // moved lazy comments off the line (C2-B-024, C2-W-151).
            return rest.trim_start_matches([' ', '\t']).is_empty()
                && ends_line_content(self.doc, path, node);
        }
        after_child(self.doc, path, **form, edges)
    }
}

fn ends_line_content(doc: V<'_>, path: &str, text: V<'_>) -> bool {
    let Some((owner, _)) = path.rsplit_once("/children/") else {
        return false;
    };
    let Some(line) = node::pointer(doc, owner).filter(|n| kind(*n) == NodeKind::Line) else {
        return false;
    };
    node::line_inlines(children(line))
        .last()
        .is_some_and(|last| node::id(last) == node::id(text))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BreakForm {
    Cell,
    Bare,
    Escaped,
}

fn break_form(doc: V<'_>, parent: &str, openers: &HashMap<&str, bool>) -> BreakForm {
    let mut path = parent.strip_suffix("/children").unwrap_or(parent);
    while let Some(node) = node::pointer(doc, path) {
        match kind(node) {
            NodeKind::CellParagraph => return BreakForm::Cell,
            NodeKind::Line => return BreakForm::Bare,
            NodeKind::Div
                if node::classes(node).last() == Some(&super::blocks::HARD_BREAKS_CLASS)
                    && !node::has(node, "title")
                    && !node::has(node, "groupLabel")
                    && openers.get(path).copied().unwrap_or(true) =>
            {
                return BreakForm::Bare;
            }
            _ => {}
        }
        let Some((parent, _)) = path.rsplit_once("/children/") else {
            break;
        };
        path = parent;
    }
    BreakForm::Escaped
}

fn followed_by_lf(
    doc: V<'_>,
    owner: &str,
    at: usize,
    form: BreakForm,
    edges: &InlineEdges,
) -> bool {
    let Some(parent) = node::pointer(doc, owner) else {
        return false;
    };
    let siblings = if kind(parent) == NodeKind::Line {
        node::line_inlines(children(parent))
    } else {
        children(parent)
    };
    for (offset, next) in siblings.from(at).into_iter().enumerate() {
        if kind(next) != NodeKind::HardBreak {
            // A new inline list escapes its initial hard break.
            let one = crate::view::Arr::one(next).unwrap_or_else(crate::view::Arr::empty);
            if let Some(first) = edges.first_content(one) {
                return starts_with_lf(first, edges);
            }
            continue;
        }
        let terminal = at + offset + 1 == siblings.len() && holds_line(parent);
        return form == BreakForm::Bare && !terminal;
    }
    if kind(parent) == NodeKind::SmallCaps {
        return after_child(doc, owner, form, edges);
    }
    holds_line(parent)
}

fn starts_with_lf(first: V<'_>, edges: &InlineEdges) -> bool {
    match kind(first) {
        NodeKind::SoftBreak => true,
        NodeKind::Text => node::text(first).starts_with('\n'),
        NodeKind::Ruby => node::list(first, "pairs")
            .and_then(crate::view::Arr::first)
            .and_then(|pair| node::list(pair, "base"))
            .and_then(|base| edges.first_content(base))
            .is_some_and(|node| starts_with_lf(node, edges)),
        _ => false,
    }
}

fn after_child(doc: V<'_>, path: &str, form: BreakForm, edges: &InlineEdges) -> bool {
    let Some((parent, index)) = path.rsplit_once("/children/") else {
        return false;
    };
    index
        .parse::<usize>()
        .is_ok_and(|at| followed_by_lf(doc, parent, at + 1, form, edges))
}

pub(super) fn append_new_losses(losses: &mut Vec<Entry>, additional: Vec<Entry>) {
    if additional.is_empty() {
        return;
    }
    let mut seen: HashSet<String> = losses
        .iter()
        .filter(|entry| entry.code == "field-unspellable")
        .filter_map(|entry| entry.path.clone())
        .collect();
    for entry in additional {
        if entry
            .path
            .as_ref()
            .is_some_and(|path| seen.insert(path.clone()))
        {
            losses.push(entry);
        }
    }
}

/// [`write_value`] with the [`JsonFacts`] of `doc`.
pub(crate) fn write_value_with(
    doc: &Value,
    settings: &Settings,
    facts: JsonFacts,
) -> (String, Vec<Entry>) {
    let pool = Pool::new();
    if !facts.attribute_lines && !facts.adjacent_plain_text {
        return write_trimmed(V::Json(doc), &pool, settings, None, Some(&facts));
    }
    let mut normalized = doc.clone();
    let mut losses = Vec::new();
    let mut kept = std::collections::HashMap::new();
    let mut offsets = std::collections::HashMap::new();
    coalesce_plain_text(&mut normalized, "", &mut kept, &mut offsets);
    let coalesced = Coalesced { kept, offsets };
    replace_attribute_lines(&mut normalized, "", &mut losses);
    let mut moved = settings.clone();
    moved.text_at = true;
    if let Some(layout) = &mut moved.layout {
        for entry in layout {
            entry.path = coalesced.forward(&entry.path);
            if let Some(wraps) = &mut entry.facts.wraps {
                for wrap in wraps {
                    wrap.offset = wrap
                        .offset
                        .saturating_add(coalesced.offsets.get(&wrap.path).copied().unwrap_or(0));
                    wrap.path = coalesced.forward(&wrap.path);
                }
            }
        }
    }
    let (source, mut written_losses, trimmed) =
        write_with_trim_map(V::Json(&normalized), &pool, &moved, None, None);
    let lines = WrittenLines {
        doc: V::Json(trimmed.as_ref().map_or(&normalized, |t| &t.doc)),
        trimmed: trimmed.as_ref().map(|t| &t.paths),
        joined: &coalesced,
    };
    let later_text_losses = joined_value_losses(V::Json(doc), &lines, &written_losses, settings);
    for entry in &mut written_losses {
        if let Some(path) = &entry.path {
            entry.path = Some(coalesced.remap(path));
        }
    }
    append_new_losses(&mut written_losses, later_text_losses);
    for entry in &mut losses {
        if let Some(path) = &entry.path {
            entry.path = Some(coalesced.remap(path));
        }
    }
    written_losses.extend(losses);
    (source, in_document_order(V::Json(doc), written_losses))
}

/// [`write_value_with`] of the importer's tree, read in place. A tree that one of the rewrites
/// before the write changes (text coalescing, attribute lines, trims) is written from its
/// `serde_json` copy.
pub(crate) fn write_imported(
    doc: &Imp,
    settings: &Settings,
    facts: JsonFacts,
) -> (String, Vec<Entry>) {
    if facts.attribute_lines
        || facts.adjacent_plain_text
        || (facts.spaced_text && trim::has_trim_target(doc))
    {
        return write_value_with(&doc.to_json(), settings, facts);
    }
    let pool = Pool::new();
    write_trimmed(V::Imp(doc), &pool, settings, None, Some(&facts))
}

/// [`write_value`] of a view; `pool` outlives the tree.
pub(crate) fn write_view<'t>(
    doc: V<'t>,
    pool: &'t Pool,
    settings: &Settings,
) -> (String, Vec<Entry>) {
    write_trimmed(doc, pool, settings, None, None)
}

/// [`write_view`] with the length of the source the tree was read from, which sizes the repair budget.
/// `facts` are those of `doc` where it is a JSON value.
pub(super) fn write_trimmed<'t>(
    doc: V<'t>,
    pool: &'t Pool,
    settings: &Settings,
    source_len: Option<usize>,
    facts: Option<&JsonFacts>,
) -> (String, Vec<Entry>) {
    let (source, entries, _) = write_with_trim_map(doc, pool, settings, source_len, facts);
    (source, entries)
}

fn write_with_trim_map<'t>(
    doc: V<'t>,
    pool: &'t Pool,
    settings: &Settings,
    source_len: Option<usize>,
    facts: Option<&JsonFacts>,
) -> (String, Vec<Entry>, Option<trim::Trimmed>) {
    // A parse gives no such spaces, so only a supplied JSON tree is trimmed.
    let recorded = |at: &str| {
        settings
            .layout
            .iter()
            .flatten()
            .find(|entry| entry.path == at)
            .and_then(|entry| entry.facts.source_format.as_deref())
    };
    let delimited = |table: &Value, at: &str| table::writes_delimited(V::Json(table), recorded(at));
    if let V::Json(value) = doc
        && let Some(trimmed) = trim::trim_with(value, &delimited, facts.map(|f| f.spaced_text))
    {
        let pool = Pool::new();
        let moved;
        let settings = if let Some(layout) = &settings.layout {
            moved = Settings {
                layout: Some(trimmed.forward_layout(layout)),
                ..settings.clone()
            };
            &moved
        } else {
            settings
        };
        let (source, mut entries) =
            write_sized(V::Json(&trimmed.doc), &pool, settings, source_len, None);
        for entry in &mut entries {
            if let Some(path) = &entry.path {
                entry.path = Some(trimmed.remap(path));
            }
        }
        drop(pool);
        return (source, entries, Some(trimmed));
    }
    let (source, entries) = write_sized(doc, pool, settings, source_len, facts);
    (source, entries, None)
}

/// [`write_trimmed`] after the trim.
pub(super) fn write_sized<'t>(
    doc: V<'t>,
    pool: &'t Pool,
    settings: &Settings,
    source_len: Option<usize>,
    facts: Option<&JsonFacts>,
) -> (String, Vec<Entry>) {
    let estimate = || facts.map_or_else(|| written_estimate(doc), |f| f.estimate);
    let budget = repair_budget(source_len.unwrap_or_else(estimate));
    let Some(marks) = spans::add(doc, facts.map(|f| f.counts)) else {
        return write_tree(doc, pool, settings, budget, facts);
    };
    let (source, mut entries) = write_tree(V::Json(&marks.doc), pool, settings, budget, None);
    for entry in &mut entries {
        if let Some(path) = &entry.path {
            entry.path = Some(marks.remap(path));
        }
    }
    for at in &marks.unspelled {
        let path = format!("{at}/rowspan");
        if !entries
            .iter()
            .any(|e| e.path.as_deref() == Some(path.as_str()))
        {
            let message =
                "Carve source cannot spell field rowspan of a table_cell node here".to_string();
            entries.push(loss_entry("field-unspellable", message, path, None));
        }
    }
    if !marks.unspelled.is_empty() {
        entries = in_document_order(doc, entries);
    }
    (source, entries)
}

pub(super) fn write_tree<'t>(
    doc: V<'t>,
    pool: &'t Pool,
    settings: &Settings,
    budget: usize,
    facts: Option<&JsonFacts>,
) -> (String, Vec<Entry>) {
    // A parse gives no such slot.
    let may_flatten = match facts {
        Some(facts) => facts.block_slots,
        None => !matches!(doc, V::Doc(_)),
    };
    let flat = may_flatten.then(|| flatten::flatten(doc, pool)).flatten();
    // The facts of `doc` are not those of its copy.
    let facts = facts.filter(|_| flat.is_none());
    let tree = (doc, flat.as_ref());
    let first = write_tree_once(
        tree,
        pool,
        settings,
        budget,
        facts,
        (true, false),
        usize::MAX,
    );
    let Written {
        source,
        entries,
        lost,
        verbatim,
        spent: first_spent,
    } = first;
    if !lost {
        return (source, entries);
    }
    // The fallback writes share a repair budget of twice the work the first one spent.
    let mut left = budget.min(first_spent.saturating_mul(FALLBACK_WORK_SHARE));
    // C2-W-088 (carve#6802): where those rounds keep a loss, rounds that report the constructs behind a stop may
    // give a form without one, and so may rounds that read the verbatim references, where `fmt` keeps that form.
    let mut modes = vec![(true, true)];
    if verbatim {
        modes.push((false, false));
    }
    for mode in modes {
        if left == 0 {
            break;
        }
        let again = write_tree_once(tree, pool, settings, budget, facts, mode, left);
        left = left.saturating_sub(again.spent);
        if !again.lost && formats_to_itself(&again.source, settings) {
            return (again.source, again.entries);
        }
    }
    (source, entries)
}

/// The fallback writes of [`write_tree`] spend at most this multiple of the first write's repair work.
pub(super) const FALLBACK_WORK_SHARE: usize = 2;

thread_local! {
    pub(super) static CHECKING_FIXED_POINT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// C2-W-003: a form the fallback rounds give is kept only where `fmt` of it gives the same bytes, read in the
/// scope of the write. A write inside that check, and one with extensions the plain parse does not read, are not
/// checked again.
pub(super) fn formats_to_itself(source: &str, settings: &Settings) -> bool {
    if !settings.extensions.is_empty() || CHECKING_FIXED_POINT.with(std::cell::Cell::get) {
        return true;
    }
    let parsed = match &settings.scope {
        Some(scope) => parse_in_scope(source, scope),
        None => parse_plain(source),
    };
    let Some(doc) = parsed else {
        return false;
    };
    let check = Settings {
        layout: None,
        source: Some(source.to_string()),
        ..settings.clone()
    };
    let (again, losses) = {
        let _checking = crate::scoped::set(&CHECKING_FIXED_POINT, true);
        format_tree(&doc, Some(source), &check)
    };
    !has_loss(&losses) && again == source
}

/// The result of one write.
pub(super) struct Written {
    source: String,
    entries: Vec<Entry>,
    /// The write lost something besides the blocks that were flattened before it.
    lost: bool,
    /// The sidecar recorded a verbatim text.
    verbatim: bool,
    /// The repair work spent.
    spent: usize,
}

/// Reports the fields written for marker-owned nodes, whether any was lost. A parse gives no term,
/// description or caption fields of its own, and the facts tell where the tree holds none.
pub(super) fn report_marker_fields(
    w: &mut Writer<'_>,
    supplied: V<'_>,
    settings: &Settings,
    facts: Option<&JsonFacts>,
) -> bool {
    if settings.parsed_source || facts.is_some_and(|f| !f.marker_nodes) {
        return false;
    }
    let before = w.sp.losses.len();
    markers::report(w, supplied);
    w.sp.losses.len() > before
}

/// One write of `supplied`, from its copy in `flat` where there is one. With `tree_refs` the rounds write each
/// reference from the tree and each group takes the verbatim texts after them; with `report` they report the
/// constructs behind a stop.
pub(super) fn write_tree_once<'t>(
    (supplied, flat): (V<'t>, Option<&(flatten::Flat<'t>, V<'t>)>),
    pool: &'t Pool,
    settings: &Settings,
    budget: usize,
    facts: Option<&JsonFacts>,
    (tree_refs, report): (bool, bool),
    cap: usize,
) -> Written {
    let doc = flat.map_or(supplied, |(_, copy)| *copy);
    let mut w = Writer::new(pool, settings.align_tables);
    w.identity_v1 = supplied
        .get("extensions")
        .and_then(V::as_array)
        .is_some_and(|items| {
            items.iter().any(|entry| {
                entry.get("name").and_then(V::as_str) == Some("carve.identity")
                    && entry.get("version").and_then(V::as_str) == Some("1")
            })
        });
    w.work_limit = budget;
    w.work_cap = cap;
    w.no_mark_text = match facts {
        Some(f) => !f.mark_text,
        None => matches!(doc, V::Json(value) if !pairs::json_has_mark_text(value)),
    };
    if facts.is_some_and(|f| !f.caret_link) {
        w.caret_links = Some(false);
    }
    w.unmarked = facts.is_some_and(|f| !f.span_marks);
    w.extensions.clone_from(&settings.extensions);
    if settings.extensions.iter().any(|e| e == "carve.tabs") {
        w.matchers.push(state::Matcher {
            form: "div".into(),
            name: "tabs".into(),
        });
    }
    w.link_keys = match &settings.scope {
        Some(scope) => std::sync::Arc::clone(&scope.link_keys),
        None => std::sync::Arc::new(
            children(doc)
                .iter()
                .filter(|n| kind(n) == NodeKind::LinkReferenceDefinition)
                .filter_map(|n| node::s(n, "key"))
                .map(str::to_string)
                .collect(),
        ),
    };
    w.track_reference_hrefs = !settings.parsed_source;
    #[cfg(test)]
    WRITTEN_BLOCKS.with(|count| count.set(count.get() + children(doc).len()));
    if let Some((flat, copy)) = flat {
        flat.prepare(&mut w, *copy, supplied, settings.layout.as_deref());
    } else if let Some(entries) = &settings.layout {
        facts::read(&mut w, doc, entries);
    }
    w.abbreviations = match &settings.scope {
        Some(scope) if !scope.abbreviations.is_empty() => {
            std::sync::Arc::clone(&scope.abbreviations)
        }
        _ => read_abbreviations(doc),
    };
    let verbatim = w
        .facts
        .as_ref()
        .is_some_and(|f| f.values().any(|x| x.raw_ref.is_some()));
    w.tree_refs = tree_refs && verbatim;
    // C2-W-088, C2-W-127: the authored-block fallback reads the source under `normalize` too.
    w.authored = settings
        .fallback_source
        .as_ref()
        .or(settings.source.as_ref())
        .cloned();
    w.report_behind = report;
    let written = write_document(&mut w, doc);
    let source = controls::keep_above(&w, written, settings.source.as_deref());
    let outer_keys = settings.scope.as_ref().map(|scope| &*scope.link_keys);
    reference_href::report(&mut w, doc, &source, outer_keys);
    let mut lost = !w.sp.losses.is_empty();
    if let Some((flat, copy)) = flat {
        flat.restore(&mut w, *copy, supplied);
        captions::report(&mut w);
    }
    lost |= report_marker_fields(&mut w, supplied, settings, facts);
    joined_code_losses::suppress_carrier_losses(&mut w, supplied);
    let entries = located(supplied, &w, settings.text_at);
    let entries = super::code_loss_alignment::reconcile(supplied, &source, entries);
    Written {
        source,
        lost: if flat.is_some() {
            lost
        } else {
            has_loss(&entries)
        },
        entries,
        verbatim,
        spent: w.work_chars,
    }
}
