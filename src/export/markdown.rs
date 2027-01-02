//! The Markdown export: `CommonMark` with the GFM tables, task lists,
//! strikethrough and footnotes. What Markdown cannot spell falls back to
//! inline HTML (escaped where it is author content) or flattens, and the
//! flattening is reported.

// The handlers of a dispatch table share one signature, so some return `Ok` only.
#![allow(clippy::unnecessary_wraps)]

use super::common::{
    Converting, Exporter, children, finds_note, flag, footnote_definitions, gfm_heading_text, int,
    is_skipped_break, is_unresolved, key_value, list, plain_inline_text, reference_label, slot,
    strip_bidi, sv, ty,
};
use super::list_table::{
    Content, Converted, Source, list_table_as_table, list_table_div_as_table, list_table_rows,
};
use super::markdown_autolinks::{Escapes, autolink_escapes};
use super::markdown_carriers::{Markers, markers};
use super::places::NodeId;
use crate::api::Error;
use crate::chars::{is_joining, is_word};
use regex::Regex;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::LazyLock;

type R = Result<String, Error>;

/// Underscore positions, in chars of the cleaned value, keyed by node.
type Pairs<'v> = HashMap<NodeId<'v>, HashSet<usize>>;

#[allow(clippy::struct_excessive_bools)] // independent switches of one export
struct State<'x, 'v> {
    x: &'x mut Exporter<'v>,
    /// Heading slugs by the id the document gave each heading: GFM has no id
    /// syntax, so a link uses the GFM slug.
    slugs: HashMap<String, String>,
    footnotes: HashSet<&'v str>,
    reserved_footnote_keys: HashSet<String>,
    inline_notes: HashMap<NodeId<'v>, (String, String)>,
    inline_note_order: Vec<(String, String)>,
    /// The list tables with an inline note, an inner one before the one around it.
    noted_tables: Vec<Converted<'v>>,
    next_inline_note: usize,
    referenced: HashSet<&'v str>,
    abbr_depth: usize,
    /// The keys and expansions written as `<abbr>` for a use of a definition.
    used_expansions: HashSet<(&'v str, String)>,
    /// Above 0 while the children of an inline node are written.
    inline_level: usize,
    /// The literal underscores of each node that can pair across the inline list being written.
    underscore_pairs: Option<Pairs<'v>>,
    /// The delimiter runs open around the inline being written.
    open: Vec<&'static str>,
    /// An inline HTML mark separates the current run from its enclosing run.
    html_boundary: bool,
    /// The current emphasis contains exactly one strong child, so their stars may form one run.
    combined_strong: bool,
    /// The next inline list written is the children of a star run written as delimiters.
    star_children: bool,
    /// The inline list being written is the children of a star run written as delimiters.
    star_edge: bool,
    /// Inside a table cell or a heading, which hold one line: a hard break is
    /// `<br>` and a soft break a space.
    single_line: usize,
    /// Above 0 while a title is written: bold inside it would close the run early.
    unwrap_strong: usize,
    /// The host whose caption a figure-group panel writes after it.
    uncaptioned: Option<NodeId<'v>>,
    /// Literal `:`, `.` and `@` that would open a GFM autolink, decided once
    /// per outermost inline list (carve#7068).
    autolinks: Option<Escapes<'v>>,
    autolink_line: bool,
    /// Text in a line block uses C2-H-043 column spacing.
    verse: VerseMode,
    /// A block quote keeps its authored empty lines after raw HTML, as the 0.1 exporter did.
    quote_depth: usize,
    /// The opt-in 0.1 Markdown carrier mode.
    roundtrip: bool,
    /// Carried colon fences around the current block.
    carrier_depth: usize,
    /// Admonition carrier pairs the GFM importer can restore around this block.
    admonition_depth: usize,
}

#[derive(Clone, Copy)]
enum VerseMode {
    Regular,
    Line,
}

impl State<'_, '_> {
    fn caption<'n>(&self, node: &'n Value) -> Option<&'n Value> {
        if self.uncaptioned == Some(NodeId::of(node)) {
            return None;
        }
        slot(node, "caption")
    }
}

mod blank_lines;
mod blocks;
mod blocks_more;
mod entry;
mod escape;
mod inline;
mod metadata;
mod pairing;
mod table;

use blank_lines::collapse_blank_lines;
use blocks::{
    BlockRun, blocks, caption_loss, caption_text, captioned, fence, fence_info, paragraph_text,
    write_block,
};
use blocks_more::{
    Shown, code_block, each_owned_node, footnote_section, heading_slugs, holds_slug_heading,
    list_block, quote, visible_footnotes, with_marker,
};
pub use entry::export_markdown;
use escape::{
    Re, clean, cleaned_len, delimited, destination_text, escape_attribute, escape_html,
    escape_raw_html, escape_text, escape_text_autolinks, escape_title, has_attributes, hit,
    html_attributes, inline_underscore_pairs, merged_underscore_pairs, pairs_of, trim_end_line,
    trim_line,
};
use inline::{
    delimited_node, element, flanking_fallback, flanking_safe, flanks, inline, is_edge, may_flank,
    punctuation_readers, single_line,
};
use metadata::{block_frontmatter, frontmatter, unwritten_note_definitions};
use pairing::{
    autolinks_of, flattened_inlines, inline_literal, inlines, mark_delimiter, slot_inlines,
};
use table::{converted_table, table};
