//! Markdown, GFM and Djot import through the HTML hub (ruling of 17
//! November, carve-js#5074): a library renders HTML and the 0.2 HTML importer
//! reads it. The steps here only add what that HTML cannot carry: raw HTML,
//! the tight-list carrier, frontmatter, math, GitHub alerts and a Djot start
//! of 0.

mod abbreviations;
mod admonition_carriers;
pub(super) mod angles;
pub(crate) mod assess;
mod backticks;
mod caret_images;
mod cell_note_keys;
mod control_url;
mod definition_carriers;
mod definition_items;
mod dialect;
pub(crate) use dialect::Reading;
mod djot_frontmatter;
mod djot_heading_refs;
pub(super) mod djot_line_ends;
mod djot_note_attrs;
mod djot_note_slots;
pub(super) mod djot_notes;
mod djot_plain_text;
mod djot_space;
mod djot_unresolved;
mod djot_whitespace_loss;
mod djot_words;
mod dollar_math;
mod dotless_labels;
mod enclosing;
mod escaped_note_brackets;
pub(crate) mod excess_cells;
pub(crate) mod fence_meta;
mod fence_options;
mod gfm_directives;
mod indented_setext;
mod lazy_html;
mod list_cap;
mod math_code;
mod math_pairing;
mod note_keys;
mod note_spacing;
mod numeric_refs;
mod recovery;
mod semantic_tags;
mod source_masks;
mod text_emails;
mod tildes;
mod title_positions;
mod www_hosts;

use super::Error;
pub(super) use enclosing::enclosing;
pub(super) use numeric_refs::character_reference;

mod destinations;
mod djot;
mod djot_losses;
mod djot_refs;
mod finish;
mod frontmatter;
mod markdown;
mod markdown_tasks;
mod notes;
mod raw_blocks;
mod reread;
use crate::import::value::Value;
#[cfg(carve_internal)]
pub(super) use destinations::directory_markdown_options;
use destinations::{Destinations, markdown_body_options};
pub(super) use destinations::{authored_destination, balanced_parentheses};
use djot::{alert, djot_events, djot_html};
use djot_losses::{
    heading_section, mark_djot_list, parenthesized_markers, record_djot_whitespace_losses,
    wrap_empty_heading,
};
use djot_refs::{
    correct_djot_email, djot_note_depth, djot_terminated, encode_djot_destinations,
    mark_trailing_breaks, open_section, render_djot_events, single_terminal_djot_note,
};
pub(super) use finish::import_notes;
pub(crate) use finish::{finish, resolve_abbreviations};
pub(crate) use frontmatter::opens_frontmatter;
use frontmatter::{
    lf_endings, mapped_shields, mark_tight, rewrite_math, split_frontmatter, yaml_mapping_shape,
};
use markdown::markdown_html;
pub(super) use markdown::markdown_options;
pub(super) use markdown::{is_image, without_line_end_space};
pub(super) use markdown_tasks::node_id;
use markdown_tasks::{alert_eligible, orphan_thematic, reference_tasks, scope_task, tabbed_break};
use notes::{
    drop_repeated_notes, flatten_nested_links, keep_image_notes, label_fold,
    note_definition_labels, read_document,
};
use raw_blocks::{attach_list_comments, fill_empty_items, restore, restore_djot_notes};
pub(super) use semantic_tags::markup_tags;
use std::collections::HashMap;

/// The input formats of `importDocument` (C2-M-001, carve-js#5074).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum ImportFormat {
    /// Selects the `Html` form.
    #[default]
    Html,
    /// `CommonMark`.
    Markdown,
    /// GitHub Flavored Markdown.
    Gfm,
    /// Selects the `Djot` form.
    Djot,
    /// `BBCode` forum markup.
    Bbcode,
}

impl ImportFormat {
    /// The `from` value as the import catalog spells it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Html => "html",
            Self::Markdown => "markdown",
            Self::Gfm => "gfm",
            Self::Djot => "djot",
            Self::Bbcode => "bbcode",
        }
    }

    /// Parses the `from` value of the JSON boundary.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "html" => Some(Self::Html),
            "markdown" => Some(Self::Markdown),
            "gfm" => Some(Self::Gfm),
            "djot" => Some(Self::Djot),
            "bbcode" => Some(Self::Bbcode),
            _ => None,
        }
    }
}

/// What the library HTML cannot hold: the frontmatter and the raw blocks
/// that placeholder comments stand for.
#[derive(Default)]
#[allow(clippy::struct_excessive_bools)] // independent facts of one import
pub(crate) struct Sink {
    /// carve#7237: the marker of the spans the Djot HTML wrote for nested links.
    pub(super) djot_nested_links: Option<String>,
    frontmatter: Option<(String, String)>,
    raw: Vec<(String, String)>,
    carrier_admonitions: HashMap<String, Value>,
    carrier_token: String,
    carrier_list_attrs: HashMap<String, Value>,
    carrier_list_token: String,
    /// The placeholder prefix, made longer until the input does not hold it, so a
    /// comment of the input is never taken for a placeholder.
    marker: String,
    gfm: bool,
    references: super::gfm::Evidence,
    abbreviations: Vec<abbreviations::Evidence>,
    /// The notes that an escaped pipe of a GFM cell calls (carve-rs#5976).
    cell_notes: cell_note_keys::Placeholders,
    djot_positions: Vec<(String, usize)>,
    /// carve#7166: the definitions of the Djot input that carry attributes.
    pub(super) djot_notes: djot_notes::Notes,
    pub(super) djot_whitespace_losses: Vec<super::Entry>,
    pub(super) djot_unresolved_losses: Vec<super::Entry>,
    /// carve-js#6958: the lists whose `(1)` delimiter is written as `.`.
    pub(super) djot_marker_losses: Vec<super::Entry>,
    /// The marker of a Djot note placeholder (carve#7576).
    djot_note_marker: String,
    /// The CRLFs of the Djot input, read as LF.
    pub(super) djot_line_ends: djot_line_ends::LineEnds,
    djot_numbers: HashMap<String, usize>,
    djot_break: Option<String>,
    /// The marker of a space after a Djot comment (carve#7040).
    djot_space: Option<String>,
    is_djot: bool,
    djot_placed: bool,
    /// Lines of the body before the first one comrak reads (the frontmatter).
    body_line: usize,
    /// The 1-based input lines where a raw span lost line-end whitespace (carve#2804).
    pub(crate) trimmed_raw_lines: Vec<usize>,
    /// The 1-based input lines of fence openers whose info string holds more than the language (carve#7851).
    pub(crate) fence_meta_lines: Vec<usize>,
    /// The body rows of the GFM tables with excess cells (C2-T-085).
    pub(crate) table_rows: Vec<excess_cells::Row>,
    /// The input lines before the body, with CR, CRLF and LF line ends counted alike.
    fence_line_base: usize,
    /// The construct assessments of a GFM import (carve#7059).
    pub(crate) assessments: Vec<assess::Assessed>,
    /// The input can hold a code span or math.
    has_code: bool,
    /// Dollar math is read, with the 0.1 rules (carve#7155).
    math: Math,
    /// The other 0.1 dialect switches.
    pub(crate) dialect: super::MarkdownDialect,
    /// The attributes Carve read from each `{...}` list of the input.
    attribute_cache: dialect::attrs::AttributeCache,
    djot_heading_refs: Option<djot_heading_refs::Refs>,
    /// carve#7573: the authored attributes of the Djot note calls.
    djot_note_attrs: Option<djot_note_attrs::NoteAttrs>,
    /// The Djot HTML holds authored markup the importer could read as note markup (carve#7561).
    pub(super) djot_note_like: bool,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Math {
    #[default]
    Off,
    On,
}

impl Sink {
    pub(crate) fn with_math(math: bool) -> Self {
        Self {
            math: if math { Math::On } else { Math::Off },
            ..Self::default()
        }
    }
}

pub(crate) fn prepare_carriers(
    parsed: &mut crate::import::ParseResult,
    input: &str,
    sink: &mut Sink,
) {
    if sink.dialect.attributes {
        dialect::attach::attach(parsed.dom_mut(), &mut sink.attribute_cache);
    }
    if let Some(marker) = &sink.djot_nested_links {
        restore_nested_links(parsed, marker);
    }
    if sink.djot_note_like {
        crate::import::notes::settle_djot_notes(parsed.dom_mut());
    }
    if sink.djot_note_like || sink.djot_nested_links.is_some() {
        return;
    }
    definition_carriers::prepare(parsed, input, sink);
    admonition_carriers::prepare(parsed, input, sink);
}

/// carve#7237: each span the Djot HTML wrote for a nested link is a link again.
fn restore_nested_links(parsed: &mut crate::import::ParseResult, marker: &str) {
    use crate::import::dom::Kind;
    for node in &mut parsed.dom_mut().nodes {
        if let Kind::Element { name, attrs, .. } = &mut node.kind
            && &**name == "span"
            && let Some(at) = attrs.iter().position(|(n, _)| n == marker)
        {
            attrs.remove(at);
            *name = html5ever::LocalName::from("a");
        }
    }
}

const PLACEHOLDER: &str = "carve-hub-raw-";

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn placeholder(sink: &mut Sink, format: &str, value: &str) -> String {
    sink.raw.push((format.to_string(), value.to_string()));
    format!("<!--{}{}-->", sink.marker, sink.raw.len() - 1)
}

/// The library HTML of `input`.
///
/// # Errors
///
/// [`Error::ImportInput`] when the library fails.
pub(crate) fn to_html(input: &str, format: ImportFormat, sink: &mut Sink) -> Result<String, Error> {
    sink.gfm = format == ImportFormat::Gfm;
    sink.has_code = input.contains(['`', '$']);
    let taken = input
        .match_indices(PLACEHOLDER)
        .map(|(at, _)| {
            input[at + PLACEHOLDER.len()..]
                .bytes()
                .take_while(|&b| b == b'x')
                .count()
                + 1
        })
        .max()
        .unwrap_or(0);
    sink.marker = format!("{PLACEHOLDER}{}", "x".repeat(taken));
    match format {
        ImportFormat::Html => Ok(input.to_string()),
        ImportFormat::Bbcode => Err(Error::option(
            "from",
            "BBCode is read by the dedicated importer",
        )),
        ImportFormat::Markdown | ImportFormat::Gfm => {
            markdown_html(input, format == ImportFormat::Gfm, sink)
        }
        ImportFormat::Djot => {
            sink.is_djot = input.contains("[^");
            sink.djot_placed = sink.is_djot && !single_terminal_djot_note(input);
            if sink.is_djot {
                sink.djot_note_marker = djot_note_slots::marker(input, &sink.marker);
            }
            sink.djot_space = djot_space::marker(input, &sink.djot_note_marker);
            let body = if let Some((masked, value)) = djot_frontmatter::extract(input) {
                sink.frontmatter = Some(("yaml".into(), value));
                std::borrow::Cow::Owned(masked)
            } else {
                std::borrow::Cow::Borrowed(input)
            };
            let (read, line_ends) = djot_line_ends::LineEnds::read(&body);
            sink.djot_line_ends = line_ends;
            Ok(djot_html(&read, sink))
        }
    }
}
