//! The canonical writer of `writer.md`: a tree, and optionally the sidecar
//! that was returned with it, as Carve source (C2-W-001). Blocks that a blank
//! line separates are written and tested on their own; a group is parsed again
//! and written again until it reads back as its blocks (C2-W-089).
//!
//! This engine places every opener found by a repair round of C2-W-088, with
//! the work limit of C2-W-133; the bytes are those the clauses define (C2-W-010).

mod align_runs;
mod attrs;
mod backtick_kind;
mod blank_lines;
mod blank_scan;
mod blocks;
mod boundaries;
mod captions;
mod carets;
mod cell_rows;
mod check;
mod cited_links;
mod claim_lines;
mod controls;
mod copied_links;
mod counter;
pub(crate) mod empty_bodies;
mod extension;
mod facts;
mod false_signs;
pub(crate) mod format_fields;
mod lead_cuts;
pub(crate) use facts::{joined_text_ranges, locate_wraps};
mod code_loss_alignment;
mod code_runs;
pub(crate) mod code_value;
mod finish;
mod flatten;
mod inline;
mod joined_code_losses;
mod joined_losses;
mod kinds;
mod leaf;
pub(crate) mod line_block_comments;
mod line_end_crs;
mod lint_marks;
mod markers;
mod memo;
mod name_spots;
pub(crate) mod node;
mod note_pairs;
mod pair_blocks;
mod pairs;
mod raw_text;
mod read_back;
mod reference_href;
mod scope;
mod selected_edges;
mod smart;
mod snippet_lines;
mod spans;
mod stage_b;
pub(crate) use spans::{RowSlot, WRITTEN_COLSPAN, table_slots};
mod authored;
mod authored_titles;
mod coalesce;
mod compare;
mod entry;
mod grammar;
mod groups;
mod hard_break_div;
mod hidden_losses;
mod host_claims;
pub(crate) mod independent_losses;
mod json_facts;
mod kept_links;
mod live_text;
mod located;
mod lost;
mod lost_attribute_lines;
mod lost_caption_ends;
mod lost_captions;
pub(crate) mod lost_declarations;
mod lost_names;
mod pair_forms;
mod pair_losses;
mod pair_nodes;
mod pair_places;
mod pair_spans;
mod read_form;
mod repair;
mod respelling;
mod source_places;
mod state;
mod stray_code;
mod table;
mod table_repair;
mod taken_blocks;
mod trim;
mod typed;
pub(crate) mod unhosted_fields;
mod unread;
use unread::report_unread;
mod unwrapped_blocks;
mod width_data;
mod written_letters;
use authored::{read_abbreviations, take_authored_blocks, take_verbatim_references};
pub(crate) use claim_lines::ClaimLines;
#[cfg(test)]
use coalesce::has_adjacent_plain_text;
use coalesce::{Coalesced, coalesce_plain_text, is_plain_imp_text, is_plain_text};
use compare::{
    GroupReads, MAX_KEPT_READ_CHARS, Reads, Round, compare_group, escape_kinds, reads_as,
    reads_back, writer_equal, written_text,
};
use entry::write_trimmed;
pub use entry::write_value;
pub(crate) use entry::{Spelled, spell_value, spell_view, write_imported, write_view};
use groups::{group_end, group_source, reset_lines, write_document};
use joined_losses::append_new_losses;
pub(crate) use json_facts::JsonFacts;
use json_facts::replace_attribute_lines;
pub(crate) use live_text::without_live_text;
pub(crate) use located::in_document_order;
use located::{located, loss_entry};
#[cfg(test)]
use repair::json_estimate;
use repair::{SavedGroup, group_node_ids, refuse_repair, repair_budget, written_estimate};

pub(crate) use blocks::include_spelling;
pub(crate) use extension::div_record;
pub(crate) use false_signs::with_false_signs;
pub(crate) use finish::{finish_losses, loses_only_cell_blocks};
pub(crate) use kept_links::with_kept_links;
pub(crate) use lost_attribute_lines::with_lost_sections_and_lines;
pub(crate) use lost_caption_ends::with_lost_caption_ends;
pub(crate) use lost_captions::with_lost_captions;
pub(crate) use read_back::ReadBack;
pub(crate) use table::display_width;
pub(crate) use unwrapped_blocks::{UnwrappedBlocks, may_unwrap, refused_paths, without_marks};

/// The visible Carve spelling of an inline attribute run, empty when there is nothing to write.
pub(crate) fn visible_attributes<'a>(node: impl Into<V<'a>>) -> String {
    attrs::plain_block(node.into())
}

use crate::api::Entry;
use crate::view::V;
#[cfg(test)]
use json_facts::has_attribute_lines;
use node::children;
use serde_json::Value;
use state::{GroupCertificate, Writer};
pub(crate) use typed::NormalizedPaths;
pub(crate) use typed::{
    for_each_owned_list_mut, for_each_owned_node, for_each_owned_node_mut, strip_line_comments,
};
pub(crate) use typed::{write_owned_normalized, write_owned_view};

pub(crate) use scope::{Definition, SourceScope};

/// How one write runs.
#[derive(Debug, Clone, Default)]
pub struct Settings {
    /// C2-W-068.
    pub align_tables: bool,
    /// The standard extensions the write enables, by name.
    pub extensions: Vec<String>,
    /// Source names reserved by registered div matchers, including custom ones.
    pub div_matchers: Vec<String>,
    /// The sidecar facts; `None` writes the defaults of C2-W-083 (C2-W-102, C2-W-127).
    pub layout: Option<Vec<facts::Entry>>,
    /// The source of the tree, for C2-W-144; `None` for a supplied tree.
    pub source: Option<String>,
    /// What the document around a nested write defines, in place of its definitions.
    pub scope: Option<SourceScope>,
    /// C2-W-088, C2-W-127: the source only the authored-block fallback reads, where `source` is withheld.
    pub fallback_source: Option<String>,
    /// The paths of the record carry the offset of a lost text value behind [`TEXT_AT`], for
    /// [`Coalesced::remap`]; only the write of joined texts asks for it and takes it out.
    pub text_at: bool,
    pub origin: Origin,
}

/// Where the written tree comes from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Origin {
    #[default]
    Supplied,
    /// The tree was just parsed from the source by `format`, so its resolved hrefs are current.
    Format,
    /// The tree is the engine's own claim input. Its hrefs are resolved in the document around it, whose headings the
    /// nested write cannot see (C2-X-026).
    ClaimInput,
}

/// Separates the offset of a lost text value from its path while joined texts are mapped back.
const TEXT_AT: char = '\u{0}';

impl Settings {
    /// Whether a body of one CR is written as an empty one. `fmt` writes a source back as the clause cases state.
    pub(crate) fn fills_crs(&self) -> bool {
        self.origin == Origin::Supplied
    }

    /// The facts of a sidecar JSON value (C2-L-009).
    #[must_use]
    pub fn with_layout(mut self, layout: Option<&Value>) -> Self {
        self.layout = layout.map(|l| facts::from_layout(V::Json(l)));
        // C2-L-056: a base64 source holds bytes, not the text the positions count.
        self.source = layout
            .filter(|l| l.get("encoding").and_then(Value::as_str) != Some("base64"))
            .and_then(|l| l.get("source"))
            .and_then(Value::as_str)
            .map(str::to_string);
        self
    }
}

/// C2-W-134: the codes that a call returning only source cannot hide.
#[must_use]
pub fn has_loss(entries: &[Entry]) -> bool {
    entries.iter().any(|e| {
        matches!(
            e.code.as_str(),
            "writer-refused" | "structure-unspellable" | "field-unspellable"
        )
    })
}

/// The canonical source of `src`: parsed, its facts read from the source unless
/// `normalize` (C2-W-127), and written. Returns the source and the writer's record.
#[must_use]
pub fn format_tree(doc: &Value, src: Option<&str>, settings: &Settings) -> (String, Vec<Entry>) {
    let pool = Pool::new();
    format_view(V::Json(doc), &pool, src, settings)
}

/// [`format_tree`] of a view; `pool` holds the nodes the writer makes and outlives the tree.
pub(crate) fn format_view<'t>(
    doc: V<'t>,
    pool: &'t Pool,
    src: Option<&str>,
    settings: &Settings,
) -> (String, Vec<Entry>) {
    let mut settings = settings.clone();
    if let Some(src) = src {
        settings.layout = Some(facts::from_source(doc, src));
        if settings.source.is_none() && settings.fallback_source.is_none() {
            settings.fallback_source = Some(src.to_string());
        }
    }
    // C2-W-016, C2-W-022: only a copy can lose the blanks that a parse keeps before a CR.
    let written = if src.is_some_and(trim::holds_spaced_cr) {
        V::Json(pool.json(doc.to_value()))
    } else {
        doc
    };
    let (output, mut entries) = write_trimmed(written, pool, &settings, src.map(str::len), None);
    if !entries.is_empty()
        && let Some(source) = settings.source.as_deref().or(src)
    {
        format_fields::locate(doc, source.as_bytes(), &mut entries);
    }
    (output, entries)
}

/// The nodes the writer makes while it writes a tree (C2-W-089 stand-ins).
pub(crate) type Pool = crate::Arena;

/// `format` of a body with every default, or `None` where the writer reports a loss.
pub(crate) fn format_plain(body: &str) -> Option<String> {
    let doc = parse_plain(body)?;
    let (out, losses) = format_tree(&doc, Some(body), &Settings::default());
    (!has_loss(&losses)).then_some(out)
}

/// [`format_plain`] inside `scope`: an escape, a term or a shortcut reference
/// in `body` is read as it reads there.
pub(crate) fn format_in_scope(body: &str, scope: &SourceScope) -> Option<String> {
    if scope.is_empty() && scope.div_matchers.is_empty() {
        return format_plain(body);
    }
    let doc = parse_in_scope(body, scope)?;
    let (out, losses) = format_tree(&doc, Some(body), &scope.settings());
    (!has_loss(&losses)).then_some(out)
}

/// [`parse_plain`] of a part of a document that defines `scope`.
pub(crate) fn parse_in_scope(body: &str, scope: &SourceScope) -> Option<Value> {
    if scope.is_empty() {
        return parse_plain(body);
    }
    crate::tree_value_in_context(body, &[&scope.link_keys], &scope.abbreviations)
}

pub(crate) fn parse_plain(body: &str) -> Option<Value> {
    crate::api::writer::tree_value(&crate::tree_json(body, &crate::RenderOptions::default())).ok()
}

/// Reads writer probes with the same definitions and standard claims as their write.
pub(crate) struct CodeReadback {
    scope: SourceScope,
    extensions: Vec<String>,
}

impl CodeReadback {
    pub(crate) fn new(scope: SourceScope, extensions: Vec<String>) -> Self {
        Self { scope, extensions }
    }

    pub(crate) fn inspect<R>(&self, source: &str, inspect: impl FnOnce(V<'_>) -> R) -> Option<R> {
        let pool = Pool::new();
        self.read(source, &pool).map(inspect)
    }

    /// [`Self::inspect`] of the parsed tree itself, where no scope and no claim need it as JSON.
    pub(crate) fn inspect_typed<R>(
        &self,
        source: &str,
        inspect: impl FnOnce(V<'_>) -> R,
    ) -> Option<R> {
        if !self.scope.is_empty() || !self.extensions.is_empty() {
            return self.inspect(source, inspect);
        }
        let arena = crate::Arena::for_input(source);
        let options = crate::RenderOptions::default();
        let read = crate::prepare_with(source, &options, &arena, None, &mut |_| {});
        let (doc, _, _) = read.ok()?;
        Some(inspect(V::Doc(arena.alloc(doc))))
    }

    /// The tree of `source`, held by `pool`.
    pub(crate) fn read<'p>(&self, source: &str, pool: &'p Pool) -> Option<V<'p>> {
        let mut parsed = parse_in_scope(source, &self.scope)?;
        extension::apply_claims(&mut parsed, &self.extensions, source, &self.scope);
        Some(V::Json(pool.json(parsed)))
    }
}

#[cfg(test)]
thread_local! {
    static REPAIR_PARSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static PAIR_SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static LINT_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static WRITTEN_BLOCKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static PROBE_SORTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static INLINE_BUFFERS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static INLINE_WRITES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static FOLDED_CHARS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static READ_CHARS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static LOSSES_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static LOSS_SEARCHES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
#[path = "tests/deep_tree_6516_test.rs"]
mod deep_tree_6516_test;

#[cfg(test)]
#[path = "tests/lint_pass_test.rs"]
mod lint_pass_test;

#[cfg(test)]
#[path = "tests/verbatim_pass_settlement_test.rs"]
mod verbatim_pass_settlement_test;

#[cfg(test)]
#[path = "tests/probe_bracket_chain_test.rs"]
mod probe_bracket_chain_test;

#[cfg(test)]
#[path = "tests/nested_inline_write_test.rs"]
mod nested_inline_write_test;

#[cfg(test)]
#[path = "tests/prune_candidates_test.rs"]
mod prune_candidates_test;

#[cfg(test)]
#[path = "tests/probe_sort_test.rs"]
mod probe_sort_test;

#[cfg(test)]
#[path = "tests/nested_write_test.rs"]
mod nested_write_test;

#[cfg(test)]
#[path = "tests/group_reads_test.rs"]
mod group_reads_test;

#[cfg(test)]
#[path = "tests/first_write_test.rs"]
mod first_write_test;

#[cfg(test)]
#[path = "tests/plain_table_certificate_test.rs"]
mod plain_table_certificate_test;
#[cfg(test)]
#[path = "tests/trailing_colon_test.rs"]
mod trailing_colon_test;

#[cfg(test)]
#[path = "tests/batched_repair_test.rs"]
mod batched_repair_test;

#[cfg(test)]
#[path = "tests/nested_span_import_cost_test.rs"]
mod nested_span_import_cost_test;

#[cfg(test)]
#[path = "tests/same_text.rs"]
mod same_text;

#[cfg(test)]
#[path = "tests/capped_run_test.rs"]
mod capped_run_test;

#[cfg(test)]
#[path = "tests/chain_batch_test.rs"]
mod chain_batch_test;

#[cfg(test)]
#[path = "tests/cell_blocks_cost_test.rs"]
mod cell_blocks_cost_test;

#[cfg(test)]
#[path = "tests/rescue_rounds_test.rs"]
mod rescue_rounds_test;

#[cfg(test)]
#[path = "tests/brace_sorts_test.rs"]
mod brace_sorts_test;

#[cfg(test)]
#[path = "tests/alt_fence_8189_test.rs"]
mod alt_fence_8189_test;

#[cfg(test)]
#[path = "tests/capped_probe_test.rs"]
mod capped_probe_test;

#[cfg(test)]
#[path = "tests/escape_prune_test.rs"]
mod escape_prune_test;

#[cfg(test)]
#[path = "tests/coalesced_path_tests.rs"]
mod coalesced_path_tests;

#[cfg(test)]
#[path = "tests/comment_kind_test.rs"]
mod comment_kind_test;

#[cfg(test)]
#[path = "tests/repair_work_growth_test.rs"]
mod repair_work_growth_test;

#[cfg(test)]
#[path = "tests/partly_lost_comment_cost_test.rs"]
mod partly_lost_comment_cost_test;

#[cfg(test)]
#[path = "tests/authored_fallback_test.rs"]
mod authored_fallback_test;

#[cfg(test)]
#[path = "tests/pair_trial_work_test.rs"]
mod pair_trial_work_test;

#[cfg(test)]
#[path = "tests/repair_limit_test.rs"]
mod repair_limit_test;

#[cfg(test)]
#[path = "tests/cell_break_fallback_test.rs"]
mod cell_break_fallback_test;
#[cfg(test)]
#[path = "tests/closer_chain_work_test.rs"]
mod closer_chain_work_test;
#[cfg(test)]
#[path = "tests/closer_cycles_test.rs"]
mod closer_cycles_test;
#[cfg(test)]
#[path = "tests/comment_behind_break_test.rs"]
mod comment_behind_break_test;

#[cfg(test)]
#[path = "tests/blank_body_test.rs"]
mod blank_body_test;

#[cfg(test)]
#[path = "tests/json_facts_tests.rs"]
mod json_facts_tests;

#[cfg(test)]
#[path = "tests/break_after_break_test.rs"]
mod break_after_break_test;

#[cfg(test)]
#[path = "tests/code_readback_claims_7991.rs"]
mod code_readback_claims_7991;

#[cfg(test)]
#[path = "tests/child_pointers.rs"]
mod child_pointers;

#[cfg(test)]
#[path = "tests/nested_claim_lines_8602.rs"]
mod nested_claim_lines_8602;

#[cfg(test)]
#[path = "tests/nested_collapsed_reference_test.rs"]
mod nested_collapsed_reference_test;

#[cfg(test)]
#[path = "tests/read_back_test.rs"]
mod read_back_test;
