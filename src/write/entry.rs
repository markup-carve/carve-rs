//! The write entry points: a value, view or tree in, source and losses out,
//! with the fallback rounds of C2-W-003.

use super::Value;
#[cfg(test)]
use super::WRITTEN_BLOCKS;
use super::boundaries::Boundaries;
use super::empty_bodies::with_filled_bodies;
use super::joined_losses::{WrittenLines, append_new_losses, joined_value_losses};
use super::line_block_comments::without_line_comments;
use super::node::children;
use super::snippet_lines::SnippetLines;
use super::state::Writer;
use super::unhosted_fields::Unhosted;
use super::{
    Coalesced, JsonFacts, Pool, Settings, captions, coalesce_plain_text, controls, facts, flatten,
    format_tree, has_loss, hidden_losses, in_document_order, joined_code_losses, located, markers,
    node, pairs, parse_in_scope, parse_plain, read_abbreviations, reference_href, repair_budget,
    replace_attribute_lines, spans, table, trim, write_document, written_estimate,
};
use crate::api::json_payload::copy_tree;
use crate::api::{Entry, WriterMark};
use crate::ast::NodeKind;
use crate::shared_value::Value as Imp;
use crate::view::V;
use crate::write::node::kind;

/// Writes the tree `doc` (its JSON value, read and checked).
#[must_use]
pub fn write_value(doc: &Value, settings: &Settings) -> (String, Vec<Entry>) {
    let (source, entries) = write_value_with(doc, settings, JsonFacts::of(doc));
    (source, entries)
}

/// [`write_value`] with the [`JsonFacts`] of `doc`.
pub(crate) fn write_value_with(
    doc: &Value,
    settings: &Settings,
    facts: JsonFacts,
) -> (String, Vec<Entry>) {
    let pool = Pool::new();
    let editable = || copy_tree(doc);
    let crs = settings.fills_crs();
    if facts.may_fill(crs) {
        return with_filled_bodies(V::Json(doc), crs, facts.may_pass_row_limit(), |bodies| {
            let Some(bodies) = bodies else {
                return write_value_with(doc, settings, facts.filled());
            };
            let mut copy = editable();
            bodies.fill_json(&mut copy);
            let facts = JsonFacts::of(&copy).filled();
            write_value_with(&copy, &bodies.moved_settings(settings), facts)
        });
    }
    if !facts.unhosted_fields && facts.line_comments() {
        return without_line_comments(V::Json(doc), |comments| {
            let Some(comments) = comments else {
                return write_value_with(doc, settings, facts.without_line_comments());
            };
            let mut copy = editable();
            comments.strip_json(&mut copy);
            let facts = JsonFacts::of(&copy).without_line_comments();
            write_value_with(&copy, &comments.moved_settings(settings), facts)
        });
    }
    if !facts.unhosted_fields && !facts.attribute_lines && !facts.adjacent_plain_text {
        return write_trimmed(V::Json(doc), &pool, settings, None, Some(&facts));
    }
    let mut normalized = editable();
    if facts.unhosted_fields {
        let unhosted = Unhosted::of(V::Json(doc), &settings.extensions);
        unhosted.for_each_removal(|path, field| {
            let node = normalized.pointer_mut(path);
            if let Some(node) = node.and_then(|node| node.as_object_mut()) {
                node.remove(field);
            }
        });
        let mut facts = JsonFacts::of(&normalized);
        facts.unhosted_fields = false;
        let (source, entries) = write_value_with(&normalized, settings, facts);
        return (source, unhosted.with_losses(V::Json(doc), entries));
    }
    let mut losses = Vec::new();
    let mut kept = std::collections::HashMap::new();
    let mut offsets = std::collections::HashMap::new();
    coalesce_plain_text(&mut normalized, "", &mut kept, &mut offsets);
    let coalesced = Coalesced { kept, offsets };
    replace_attribute_lines(&mut normalized, "", &mut losses);
    let moved = moved_settings(settings, &coalesced);
    let (result, trimmed) = write_with_trim_map(V::Json(&normalized), &pool, &moved, None, None);
    let source = result.source;
    let mut written_losses = result.entries;
    drop_flattened(&mut written_losses);
    let lines = WrittenLines {
        edges: *result.boundaries.unwrap_or_default(),
        doc: V::Json(trimmed.as_ref().map_or(&normalized, |t| &t.doc)),
        trimmed: trimmed.as_ref().map(|t| &t.paths),
        joined: &coalesced,
    };
    let later_text_losses = joined_value_losses(V::Json(doc), &lines, &written_losses);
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
    let losses =
        super::unhosted_fields::without_covered_values(V::Json(doc), &written_losses, losses);
    written_losses.extend(losses);
    (source, in_document_order(V::Json(doc), written_losses))
}

/// Takes the mark off the reports `entries` of a write whose tree is a changed copy of the supplied one. Its source says
/// nothing of what the change lost.
pub(super) fn drop_flattened(entries: &mut [Entry]) {
    for entry in entries {
        if entry.mark == WriterMark::Flattened {
            entry.mark = WriterMark::None;
        }
    }
}

/// `settings` with the layout at the paths of the coalesced tree.
fn moved_settings(settings: &Settings, coalesced: &Coalesced) -> Settings {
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
    moved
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
        || facts.unhosted_fields
        || facts.has_empty_bodies(settings.fills_crs())
        || facts.line_comments()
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

/// The spelling of a claimed node.
pub(crate) struct Spelled {
    pub(crate) text: String,
    /// The writer reports a loss.
    pub(crate) lost: bool,
    /// No repair or refused lint round spelled the group as a whole, so a block in it is written alone the same way.
    pub(crate) settled: bool,
}

/// The spelling of the tree `doc`.
pub(crate) fn spell_value(doc: &Value, settings: &Settings) -> Spelled {
    let facts = JsonFacts::of(doc);
    if facts.unhosted_fields
        || facts.has_empty_bodies(settings.fills_crs())
        || facts.line_comments()
        || facts.attribute_lines
        || facts.adjacent_plain_text
    {
        let (text, entries) = write_value_with(doc, settings, facts);
        return Spelled {
            text,
            lost: has_loss(&entries),
            settled: false,
        };
    }
    spell(V::Json(doc), &Pool::new(), settings, Some(&facts))
}

/// [`spell_value`] of a view; `pool` outlives the tree.
pub(crate) fn spell_view<'t>(doc: V<'t>, pool: &'t Pool, settings: &Settings) -> Spelled {
    spell(doc, pool, settings, None)
}

fn spell<'t>(
    doc: V<'t>,
    pool: &'t Pool,
    settings: &Settings,
    facts: Option<&JsonFacts>,
) -> Spelled {
    let (written, trimmed) = write_with_trim_map(doc, pool, settings, None, facts);
    let lost = has_loss(&written.entries);
    Spelled {
        text: written.source,
        lost,
        settled: !lost && written.settled && trimmed.is_none(),
    }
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
    let (result, _) = write_with_trim_map(doc, pool, settings, source_len, facts);
    (result.source, result.entries)
}

fn write_with_trim_map<'t>(
    doc: V<'t>,
    pool: &'t Pool,
    settings: &Settings,
    source_len: Option<usize>,
    facts: Option<&JsonFacts>,
) -> (Written, Option<trim::Trimmed>) {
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
        let mut result = write_sized(V::Json(&trimmed.doc), &pool, settings, source_len, None);
        drop_flattened(&mut result.entries);
        for entry in &mut result.entries {
            if let Some(path) = &entry.path {
                entry.path = Some(trimmed.remap(path));
            }
        }
        drop(pool);
        return (result, Some(trimmed));
    }
    (write_sized(doc, pool, settings, source_len, facts), None)
}

/// [`write_trimmed`] after the trim.
pub(super) fn write_sized<'t>(
    doc: V<'t>,
    pool: &'t Pool,
    settings: &Settings,
    source_len: Option<usize>,
    facts: Option<&JsonFacts>,
) -> Written {
    if let Some(lines) = SnippetLines::of(doc) {
        return write_snippet_lines(doc, &lines, settings, source_len);
    }
    let estimate = || facts.map_or_else(|| written_estimate(doc), |f| f.estimate);
    let budget = repair_budget(source_len.unwrap_or_else(estimate));
    let Some(marks) = spans::add(doc, facts.map(|f| f.counts)) else {
        return write_tree(doc, pool, settings, budget, facts);
    };
    let copy = marks.doc();
    let facts = match copy {
        V::Imp(imported) => Some(facts.map_or_else(
            || JsonFacts::of_imported(imported),
            |facts| facts.with_marks(),
        )),
        _ => None,
    };
    let mut result = write_tree(copy, pool, settings, budget, facts.as_ref());
    if let Some(edges) = &mut result.boundaries {
        **edges = edges.mapped(copy, doc, |path| marks.remap(path));
    }
    let mut entries = marks.remapped(result.entries);
    if !marks.lost.is_empty() {
        let losses = marks.lost.losses(doc, &entries);
        entries.extend(losses);
    }
    result.entries = in_document_order(doc, entries);
    result
}

/// [`write_sized`] of the copy whose snippet values stand on one line, with the losses of `doc`.
fn write_snippet_lines(
    doc: V<'_>,
    lines: &SnippetLines,
    settings: &Settings,
    source_len: Option<usize>,
) -> Written {
    let pool = Pool::new();
    let copy = lines.doc.doc();
    let (mut result, trimmed) = write_with_trim_map(copy, &pool, settings, source_len, None);
    if let Some(edges) = &mut result.boundaries {
        **edges = match &trimmed {
            Some(trimmed) => edges.mapped(V::Json(&trimmed.doc), doc, |path| trimmed.remap(path)),
            None => edges.mapped(copy, doc, str::to_string),
        };
    }
    result.entries = lines.with_losses(doc, result.entries, settings.text_at);
    result
}

pub(super) fn write_tree<'t>(
    doc: V<'t>,
    pool: &'t Pool,
    settings: &Settings,
    budget: usize,
    facts: Option<&JsonFacts>,
) -> Written {
    // A parse gives no such slot.
    let may_flatten = match facts {
        Some(facts) => facts.block_slots || facts.may_pass_row_limit(),
        None => !matches!(doc, V::Doc(_)) || flatten::may_pass_row_limit(doc),
    };
    let flat = may_flatten
        .then(|| flatten::flatten(doc, pool, settings.layout.as_deref()))
        .flatten();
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
    if first.losses != Losses::Found {
        return first;
    }
    // The fallback writes share a repair budget of twice the work the first one spent.
    let mut left = budget.min(first.spent.saturating_mul(FALLBACK_WORK_SHARE));
    // C2-W-088 (carve#6802): where those rounds keep a loss, rounds that report the constructs behind a stop may
    // give a form without one, and so may rounds that read the verbatim references, where `fmt` keeps that form.
    let mut modes = vec![(true, true)];
    if first.verbatim {
        modes.push((false, false));
    }
    for mode in modes {
        if left == 0 {
            break;
        }
        let mut again = write_tree_once(tree, pool, settings, budget, facts, mode, left);
        left = left.saturating_sub(again.spent);
        if again.losses == Losses::None && formats_to_itself(&again.source, settings) {
            again.settled = false;
            return again;
        }
    }
    first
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

/// What a write lost besides the blocks that were flattened before it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Losses {
    None,
    Found,
    /// Every write loses it, see [`super::state::Settlement::unreadable_break`].
    Certain,
}

/// The result of one write.
pub(super) struct Written {
    pub(super) source: String,
    pub(super) entries: Vec<Entry>,
    pub(super) boundaries: Option<Box<Boundaries>>,
    losses: Losses,
    /// The sidecar recorded a verbatim text.
    verbatim: bool,
    /// The repair work spent.
    pub(super) spent: usize,
    /// See [`Spelled::settled`].
    settled: bool,
}

/// Reports the fields written for marker-owned nodes, whether any was lost. A parse gives no term,
/// description or caption fields of its own, and the facts tell where the tree holds none.
pub(super) fn report_marker_fields(
    w: &mut Writer<'_>,
    supplied: V<'_>,
    settings: &Settings,
    facts: Option<&JsonFacts>,
) -> bool {
    if settings.origin == super::Origin::Format || facts.is_some_and(|f| !f.marker_nodes) {
        return false;
    }
    let before = w.sp.losses.len();
    markers::report(w, supplied);
    w.sp.losses.len() > before
}

pub(super) fn configure_extensions(w: &mut Writer<'_>, settings: &Settings) {
    w.extensions.clone_from(&settings.extensions);
    if let Some(scope) = &settings.scope {
        w.div_matchers.clone_from(&scope.div_matchers);
        w.named_divs.clone_from(&scope.named_divs);
    }
    w.div_matchers.extend_from_slice(&settings.div_matchers);
    for name in &settings.extensions {
        if name == "carve.tabs" {
            w.div_matchers.push("tabs".into());
        } else if let Some(bundle) = crate::api::extensions::standard(name) {
            w.div_matchers.extend(
                bundle
                    .matchers
                    .into_iter()
                    .filter(|m| m.form() == crate::ast::ExtensionForm::Div)
                    .map(|m| m.name),
            );
        }
    }
}

fn configure_writer(
    w: &mut Writer<'_>,
    supplied: V<'_>,
    doc: V<'_>,
    settings: &Settings,
    facts: Option<&JsonFacts>,
) {
    w.boundaries = settings.text_at.then(Box::default);
    w.identity_v1 = node::declares_identity(supplied);
    w.no_mark_text = match facts {
        Some(f) => !f.mark_text,
        None => matches!(doc, V::Json(value) if !pairs::json_has_mark_text(value)),
    };
    if facts.is_some_and(|f| !f.caret_link) {
        w.caret_links = Some(false);
    }
    w.unmarked = facts.is_some_and(|f| !f.span_marks);
    configure_extensions(w, settings);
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
    w.origin = settings.origin;
    w.abbreviations = match &settings.scope {
        Some(scope) if !scope.abbreviations.is_empty() => {
            std::sync::Arc::clone(&scope.abbreviations)
        }
        _ => read_abbreviations(doc),
    };
}

/// The losses of a write that gave `source`, which is read back at most once. `only_blocks` tells that `w` holds those of
/// the blocks of table cells and no other.
fn loss_entries(
    w: &mut Writer<'_>,
    supplied: V<'_>,
    source: &str,
    settings: &Settings,
    only_blocks: bool,
) -> Vec<Entry> {
    let parsed = std::cell::LazyCell::new(|| parse_plain(source));
    let readback = || parsed.as_ref().map(V::Json);
    joined_code_losses::suppress_carrier_losses(w, supplied);
    let known = w.sp.losses.len();
    if settings.origin != super::Origin::Format {
        hidden_losses::report(w, supplied, &readback);
    }
    let mut entries = located(supplied, w, settings.text_at);
    if only_blocks && w.sp.losses.len() == known {
        for entry in entries.iter_mut().filter(|entry| is_lost_node(entry)) {
            entry.mark = WriterMark::Flattened;
        }
    }
    super::code_loss_alignment::reconcile(supplied, source, entries, &readback)
}

/// Whether `entry` reports a whole node, without the mark of another step.
fn is_lost_node(entry: &Entry) -> bool {
    entry.code == "structure-unspellable" && entry.mark == WriterMark::None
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
    configure_writer(&mut w, supplied, doc, settings, facts);
    w.work_limit = budget;
    w.work_cap = cap;
    #[cfg(test)]
    WRITTEN_BLOCKS.with(|count| count.set(count.get() + children(doc).len()));
    if let Some((flat, copy)) = flat {
        flat.prepare(&mut w, *copy, supplied, settings.layout.as_deref());
    } else if let Some(entries) = &settings.layout {
        facts::read(&mut w, doc, entries);
    }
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
    w.pair_forms.is_fallback = report || !tree_refs;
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
    let only_blocks = !lost && flat.is_some_and(|(flat, _)| flat.loses_only_cell_blocks());
    let entries = loss_entries(&mut w, supplied, &source, settings, only_blocks);
    if flat.is_none() {
        lost = has_loss(&entries);
    }
    Written {
        source,
        losses: match (lost, w.settlement.unreadable_break) {
            (false, _) => Losses::None,
            (true, false) => Losses::Found,
            (true, true) => Losses::Certain,
        },
        entries,
        verbatim,
        spent: w.work_chars,
        settled: !w.settlement.repaired,
        boundaries: w.boundaries,
    }
}
