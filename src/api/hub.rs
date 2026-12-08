//! Markdown, GFM and Djot import through the HTML hub (ruling of 17
//! November, carve-js#5074): a library renders HTML and the 0.2 HTML importer
//! reads it. The steps here only add what that HTML cannot carry: raw HTML,
//! the tight-list carrier, frontmatter, math, GitHub alerts and a Djot start
//! of 0.

mod abbreviations;
mod admonition_carriers;
mod angles;
pub(crate) mod assess;
mod backticks;
mod caret_images;
mod cell_note_keys;
mod control_url;
mod definition_carriers;
mod dialect;
pub(crate) use dialect::Reading;
mod djot_frontmatter;
mod djot_heading_refs;
mod djot_note_attrs;
mod djot_note_slots;
pub(super) mod djot_notes;
mod djot_space;
mod djot_unresolved;
mod djot_whitespace_loss;
mod djot_words;
mod dollar_math;
mod enclosing;
mod gfm_directives;
mod lazy_html;
mod math_code;
mod math_pairing;
mod numeric_refs;
mod recovery;
mod semantic_tags;
mod tildes;
mod title_positions;
mod www_hosts;

use super::Error;
use enclosing::enclosing;
pub(super) use numeric_refs::character_reference;

mod reread;
use crate::import::value::{Value, arr, obj};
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
    djot_positions: Vec<(String, usize)>,
    /// carve#7166: the definitions of the Djot input that carry attributes.
    pub(super) djot_notes: djot_notes::Notes,
    pub(super) djot_whitespace_losses: Vec<super::Entry>,
    pub(super) djot_unresolved_losses: Vec<super::Entry>,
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
    /// The construct assessments of a GFM import (carve#7059).
    pub(crate) assessments: Vec<assess::Assessed>,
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

pub(crate) fn prepare_carriers(parsed: &mut crate::import::Parsed, input: &str, sink: &mut Sink) {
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
fn restore_nested_links(parsed: &mut crate::import::Parsed, marker: &str) {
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
            sink.djot_space = djot_space::marker(input);
            let body = if let Some((masked, value)) = djot_frontmatter::extract(input) {
                sink.frontmatter = Some(("yaml".into(), value));
                std::borrow::Cow::Owned(masked)
            } else {
                std::borrow::Cow::Borrowed(input)
            };
            Ok(djot_html(&body, sink))
        }
    }
}

/// `CommonMark` has no notes, so only a definition, an autolink or an empty title
/// changes what the reference scan restores there.
fn wants_reference_scan(read: &str, gfm: bool) -> bool {
    let scan = if gfm {
        read.contains('[')
    } else {
        read.contains("]:") || read.contains("\"\"") || read.contains("''") || read.contains("()")
    };
    scan || read.contains('<') || super::gfm::misread_escapes(read)
}

pub(super) fn markdown_options(input: &str, gfm: bool) -> comrak::Options<'static> {
    let mut o = comrak::Options::default();
    // comrak skips a leading U+FEFF before its frontmatter scan (carve#6447).
    let start = input.strip_prefix('\u{feff}').unwrap_or(input);
    let toml = start.starts_with("+++\n") || start.starts_with("+++\r\n");
    o.extension.front_matter_delimiter = Some(if toml { "+++" } else { "---" }.into());
    o.render.r#unsafe = true;
    o.extension.block_directive = gfm_directives::has_named_opener(input);
    if gfm {
        o.extension.table = true;
        o.extension.strikethrough = true;
        o.extension.tasklist = true;
        o.extension.footnotes = true;
        o.extension.autolink = true;
    }
    o
}

/// Markdown (`CommonMark`) or GFM to HTML with comrak, the cmark-gfm port.
fn markdown_html(input: &str, gfm: bool, sink: &mut Sink) -> Result<String, Error> {
    let whole = input;
    let (input, options) = match split_frontmatter(input) {
        Some((format, value, rest)) => {
            sink.frontmatter = Some((format, value));
            sink.body_line = input
                .get(..input.len() - rest.len())
                .map_or(0, |head| head.matches('\n').count());
            let mut options = markdown_options(rest, gfm);
            options.extension.front_matter_delimiter = None;
            (rest, options)
        }
        None => (input, markdown_body_options(input, gfm)),
    };
    let mut options = options;
    options.extension.math_dollars = sink.math == Math::On;
    options.extension.math_code = sink.math == Math::On;
    // The lines the frontmatter took, for the source lines of the assessments.
    let base = whole
        .get(..whole.len() - input.len())
        .map_or(0, |head| lf_endings(head).matches('\n').count());
    let input = lf_endings(input);
    let (input, mut fences) = dialect::mask_fences(input, &mut options, sink);
    let repair = numeric_refs::Repair::new(&input);
    let input = repair.as_ref().map_or(input, |repair| {
        std::borrow::Cow::Owned(repair.source().to_owned())
    });
    let arena = comrak::Arena::new();
    let (mut text, mut shields) = recovered_source(&input, &options, gfm);
    let mut reread = read_document(&arena, &text, &options, &sink.marker, gfm);
    let lazy = lazy_html::rewrite(reread.root, &input, &options);
    if let Some(lazy) = &lazy {
        (text, shields) = recovered_source(lazy, &options, gfm);
        reread = read_document(&arena, &text, &options, &sink.marker, gfm);
    }
    let input = text.as_ref();
    let root = reread.root;
    let read = reread.text.as_deref().unwrap_or(input);
    control_url::recover_gfm(&arena, root, read, gfm);
    if gfm {
        www_hosts::link(&arena, root, read);
    }
    let shields = mapped_shields(input, read, &shields);
    title_positions::restore(root, read);
    caret_images::restore(root, read);
    flatten_nested_links(&arena, root, read);
    drop_repeated_notes(root);
    keep_image_notes(&arena, root, read);
    reference_tasks(root, read, gfm);
    if sink.abbreviations_on() && read.contains("*[") {
        sink.abbreviations = abbreviations::evidence(root, read);
        if reread.text.is_some() {
            for evidence in &mut sink.abbreviations {
                evidence.read_back(|text| reread.read_back(text));
            }
        }
    }
    let noted = if gfm {
        uncalled_notes(&arena, root, read, &options)
    } else {
        None
    };
    if wants_reference_scan(read, gfm) {
        sink.references = super::gfm::collect(root, noted, read, &shields, gfm);
        if reread.text.is_some() {
            sink.references.read_back(|text| reread.read_back(text));
        }
    }
    if gfm {
        let lines = assess::Lines {
            text: read,
            starts: std::iter::once(0)
                .chain(read.match_indices('\n').map(|(at, _)| at + 1))
                .collect(),
            base,
            math_fence: usize::MAX,
        };
        // The Markdown extension reports a typed --- opener as a YAML token
        // even when its captured format is toml or json (carve#7197).
        let frontmatter = sink.frontmatter.as_ref().map(|_| {
            if whole
                .strip_prefix('\u{feff}')
                .unwrap_or(whole)
                .starts_with("+++")
            {
                "toml"
            } else {
                "yaml"
            }
        });
        sink.assessments = assess::collect(
            noted.unwrap_or(root),
            &lines,
            &sink.references.assessed,
            frontmatter,
        );
    }
    let destinations = Destinations::new(&sink.marker).held(root, read);
    let tight = transform_markdown_nodes(&arena, root, read, gfm, sink);
    restore_numeric_evidence(sink, repair.as_ref());
    if sink.math == Math::On {
        rewrite_math(&arena, root, read, &options);
    }
    dialect::read(&arena, root, read, sink, fences.as_mut());
    keep_alt_breaks(root);
    gfm_directives::restore(&arena, root, read);
    let mut out = String::new();
    comrak::format_html(root, &options, &mut out).map_err(|e| Error::ImportInput {
        message: e.to_string(),
    })?;
    let out = destinations.restore(&out);
    let out = repair
        .as_ref()
        .and_then(|r| r.restore_text(&out))
        .unwrap_or(out);
    Ok(mark_tight(&out, &tight))
}

/// The text comrak reads and the escapes in it that shield an angle destination.
fn recovered_source<'t>(
    input: &'t str,
    options: &comrak::Options<'_>,
    gfm: bool,
) -> (std::borrow::Cow<'t, str>, Vec<usize>) {
    match gfm
        .then(|| recovery::recover_destinations(input, options))
        .flatten()
    {
        Some(recovered) => (recovered.text.into(), recovered.shields),
        None => (input.into(), Vec::new()),
    }
}

fn restore_numeric_evidence(sink: &mut Sink, repair: Option<&numeric_refs::Repair>) {
    let Some(repair) = repair else { return };
    sink.references.read_back(|text| repair.restore_text(text));
    sink.references
        .restore_decoded_hrefs(|text| repair.restore_text(text));
    for evidence in &mut sink.abbreviations {
        evidence.read_back(|text| repair.restore_text(text));
    }
    for (_, value) in &mut sink.raw {
        if let Some(restored) = repair.restore_text(value) {
            *value = restored;
        }
    }
    for assessed in &mut sink.assessments {
        assessed.read_back(|text| repair.restore_text(text));
    }
}

/// The tree with every note definition in its place, when `root` misses one: comrak
/// drops a note nobody calls, and with it the blocks that say where it ends.
fn uncalled_notes<'a>(
    arena: &'a comrak::Arena<'a>,
    root: comrak::nodes::Node<'a>,
    read: &str,
    options: &comrak::Options<'_>,
) -> Option<comrak::nodes::Node<'a>> {
    if !read.contains("[^") || !read.contains("]:") {
        return None;
    }
    let present: std::collections::HashSet<String> = root
        .descendants()
        .filter_map(|node| match &node.data.borrow().value {
            comrak::nodes::NodeValue::FootnoteDefinition(note) => Some(label_fold(&note.name)),
            _ => None,
        })
        .collect();
    note_definition_labels(read, root)
        .into_iter()
        .any(|(start, end)| !present.contains(&label_fold(&read[start..end])))
        .then(|| {
            let mut options = options.clone();
            options.parse.leave_footnote_definitions = true;
            let noted = comrak::parse_document(arena, read, &options);
            title_positions::restore(noted, read);
            noted
        })
}

fn transform_markdown_nodes<'a>(
    arena: &'a comrak::Arena<'a>,
    root: comrak::nodes::Node<'a>,
    input: &str,
    gfm: bool,
    sink: &mut Sink,
) -> Vec<bool> {
    use comrak::nodes::NodeValue;
    let mut tight = Vec::new();
    let mut in_images = std::collections::HashSet::new();
    let nodes: Vec<_> = enclosing(root, is_image)
        .map(|(node, image)| {
            if image.is_some() {
                in_images.insert(node_id(node));
            }
            node
        })
        .collect();
    let source_lines: Vec<_> = if gfm && (input.contains('[') || input.contains("\t ")) {
        input.lines().collect()
    } else {
        Vec::new()
    };
    let mut semantic = if gfm && input.contains('<') {
        semantic_tags::paired(&nodes, &source_lines)
    } else {
        std::collections::HashSet::new()
    };
    semantic.extend(paired_abbreviation_tags(&nodes, gfm));
    for node in nodes {
        let value = node.data.borrow().value.clone();
        if matches!(value, NodeValue::HtmlInline(_)) && in_images.contains(&node_id(node)) {
            // GFM: an image description is its plain string, without raw HTML (carve-js#5815).
            node.detach();
            continue;
        }
        if rewrite_source_node(arena, node, &value, sink, &semantic, &source_lines) {
            continue;
        }
        match value {
            NodeValue::List(list) => tight.push(list.tight),
            _ if gfm => rewrite_gfm_node(arena, node, &value, &source_lines),
            _ => {}
        }
    }
    tight
}

/// The GFM extensions whose reach or reading differs from comrak's.
fn rewrite_gfm_node<'a>(
    arena: &'a comrak::Arena<'a>,
    node: comrak::nodes::Node<'a>,
    value: &comrak::nodes::NodeValue,
    source_lines: &[&str],
) {
    use comrak::nodes::NodeValue;
    match value {
        NodeValue::BlockQuote if alert_eligible(node, source_lines) => alert(arena, node),
        NodeValue::TaskItem(task) => scope_task(arena, node, task, source_lines),
        NodeValue::LineBreak => tabbed_break(arena, node, source_lines),
        NodeValue::Paragraph if follows_tight_paragraph(node) => {
            node.prepend(arena.alloc(NodeValue::HtmlInline("<p>".into()).into()));
            node.append(arena.alloc(NodeValue::HtmlInline("</p>".into()).into()));
        }
        _ => {}
    }
}

/// A footnote definition stood between this paragraph of a tight item and an earlier
/// one; comrak moves it away and writes both without tags (carve#7486).
fn follows_tight_paragraph(node: comrak::nodes::Node<'_>) -> bool {
    use comrak::nodes::NodeValue;
    let is_paragraph =
        |n: comrak::nodes::Node<'_>| matches!(n.data.borrow().value, NodeValue::Paragraph);
    node.previous_sibling().is_some_and(is_paragraph)
        && node
            .parent()
            .and_then(comrak::arena_tree::Node::parent)
            .is_some_and(
                |list| matches!(&list.data.borrow().value, NodeValue::List(list) if list.tight),
            )
}

fn rewrite_source_node<'a>(
    arena: &'a comrak::Arena<'a>,
    node: comrak::nodes::Node<'a>,
    value: &comrak::nodes::NodeValue,
    sink: &mut Sink,
    semantic: &std::collections::HashSet<usize>,
    source_lines: &[&str],
) -> bool {
    use comrak::nodes::{NodeThematicBreak, NodeValue};
    let html = |text: String| arena.alloc(NodeValue::HtmlInline(text).into());
    match value {
        NodeValue::Paragraph if sink.gfm && orphan_thematic(node, source_lines) => {
            for child in node.children().collect::<Vec<_>>() {
                child.detach();
            }
            node.data.borrow_mut().value = NodeValue::ThematicBreak(NodeThematicBreak::default());
        }
        NodeValue::HtmlBlock(block) => {
            let literal = placeholder(sink, "html", &block.literal) + "\n";
            let mut block = block.clone();
            block.literal = literal;
            node.data.borrow_mut().value = NodeValue::HtmlBlock(block);
        }
        NodeValue::HtmlInline(text) => {
            if !semantic.contains(&node_id(node)) {
                let line = node.data.borrow().sourcepos.start.line;
                let text = trimmed_raw_span(sink, text, line);
                let span = format!(r#"<span data-carve-raw="html">{}</span>"#, escape(&text));
                node.insert_before(html(span));
                node.detach();
            }
        }
        _ => return false,
    }
    true
}

/// comrak writes a break in an image description as a space; the alt text keeps its lines (carve#7516).
fn keep_alt_breaks(root: comrak::nodes::Node<'_>) {
    use comrak::arena_tree::NodeEdge;
    use comrak::nodes::NodeValue;
    let mut images = 0usize;
    for edge in root.traverse() {
        match edge {
            NodeEdge::Start(node) => {
                let value = &mut node.data.borrow_mut().value;
                match value {
                    NodeValue::Image(_) => images += 1,
                    NodeValue::SoftBreak | NodeValue::LineBreak if images > 0 => {
                        *value = NodeValue::Text("\n".into());
                    }
                    _ => {}
                }
            }
            NodeEdge::End(node) => {
                if matches!(node.data.borrow().value, NodeValue::Image(_)) {
                    images -= 1;
                }
            }
        }
    }
}

fn is_image(node: comrak::nodes::Node<'_>) -> bool {
    matches!(node.data.borrow().value, comrak::nodes::NodeValue::Image(_))
}

/// A raw span cannot end a content line in whitespace (carve#2804): the span keeps
/// its text without it, and the line is recorded as a degraded loss.
fn trimmed_raw_span<'t>(sink: &mut Sink, text: &'t str, line: usize) -> std::borrow::Cow<'t, str> {
    if !text.contains(" \n") && !text.contains("\t\n") {
        return text.into();
    }
    let mut out = String::with_capacity(text.len());
    for (at, part) in text.split_inclusive('\n').enumerate() {
        let Some(content) = part.strip_suffix('\n') else {
            out.push_str(part);
            continue;
        };
        let kept = content.trim_end_matches([' ', '\t']);
        if kept.len() < content.len() {
            sink.trimmed_raw_lines.push(sink.body_line + line + at);
        }
        out.push_str(kept);
        out.push('\n');
    }
    out.into()
}

/// A box is read on a list item in any container (carve-js#6112), but only with
/// a space, `x` or `X` in the pair and a space or tab, then content, after it on
/// that line (carve-php#2366); comrak reads more. Otherwise the item keeps the pair as text.
fn scope_task<'a>(
    arena: &'a comrak::Arena<'a>,
    item: comrak::nodes::Node<'a>,
    task: &comrak::nodes::NodeTaskItem,
    lines: &[&str],
) {
    use comrak::nodes::NodeValue;
    let at = task.symbol_sourcepos.start;
    let Some(line) = lines.get(at.line.saturating_sub(1)) else {
        return;
    };
    let bytes = line.as_bytes();
    let symbol = at.column.saturating_sub(1);
    if symbol == 0 || bytes.get(symbol - 1) != Some(&b'[') || bytes.get(symbol + 1) != Some(&b']') {
        return;
    }
    if box_shape(line, symbol - 1) {
        return;
    }
    let list = item
        .parent()
        .and_then(|parent| match &parent.data.borrow().value {
            NodeValue::List(list) => Some(list.clone()),
            _ => None,
        })
        .unwrap_or_default();
    item.data.borrow_mut().value = NodeValue::Item(list);
    literal_pair(arena, item, line, symbol - 1, at.line);
}

/// Runs before the assessments and the reference evidence, which read the box.
fn reference_tasks(root: comrak::nodes::Node<'_>, read: &str, gfm: bool) {
    use comrak::nodes::NodeValue;
    if !gfm || !read.contains('[') {
        return;
    }
    let items: Vec<_> = root
        .descendants()
        .filter(|n| matches!(n.data.borrow().value, NodeValue::Item(_)))
        .collect();
    if items.is_empty() {
        return;
    }
    let lines: Vec<&str> = read.lines().collect();
    for item in items {
        reference_task(item, &lines);
    }
}

/// cmark-gfm reads the box before inlines, so a `[x]` that also names a link
/// definition is still a task box (carve#2273); comrak has made it a link.
fn reference_task(item: comrak::nodes::Node<'_>, lines: &[&str]) {
    use comrak::nodes::NodeValue;
    let Some(link) = item
        .first_child()
        .filter(|p| matches!(p.data.borrow().value, NodeValue::Paragraph))
        .and_then(comrak::arena_tree::Node::first_child)
        .filter(|l| matches!(l.data.borrow().value, NodeValue::Link(_)))
    else {
        return;
    };
    let pos = link.data.borrow().sourcepos;
    let Some(line) = lines.get(pos.start.line.saturating_sub(1)) else {
        return;
    };
    let open = pos.start.column.saturating_sub(1);
    let shortcut = pos.end.line == pos.start.line && pos.end.column == pos.start.column + 2;
    if !shortcut || !box_shape(line, open) {
        return;
    }
    let symbol = line.as_bytes().get(open + 1).copied().unwrap_or(b' ');
    box_task(item, link, symbol, pos);
}

/// A `[ ]`, `[x]` or `[X]` at `open`, then a space or tab and more content.
fn box_shape(line: &str, open: usize) -> bool {
    let bytes = line.as_bytes();
    bytes.get(open) == Some(&b'[')
        && matches!(bytes.get(open + 1), Some(b' ' | b'x' | b'X'))
        && bytes.get(open + 2) == Some(&b']')
        && matches!(bytes.get(open + 3), Some(b' ' | b'\t'))
        && line
            .get(open + 3..)
            .is_some_and(|rest| !rest.trim_matches([' ', '\t']).is_empty())
}

/// Turns `item` into the task item comrak reads when no definition matches.
fn box_task<'a>(
    item: comrak::nodes::Node<'a>,
    link: comrak::nodes::Node<'a>,
    symbol: u8,
    pos: comrak::nodes::Sourcepos,
) {
    use comrak::nodes::{NodeTaskItem, NodeValue};
    if let Some(next) = link.next_sibling() {
        let mut data = next.data.borrow_mut();
        if let NodeValue::Text(text) = &mut data.value {
            *text = text.trim_start_matches([' ', '\t']).to_owned().into();
        }
    }
    link.detach();
    let mut symbol_sourcepos = pos;
    symbol_sourcepos.start.column += 1;
    symbol_sourcepos.end.column = symbol_sourcepos.start.column;
    let mut task = NodeTaskItem::new((symbol != b' ').then_some(char::from(symbol)));
    task.symbol_sourcepos = symbol_sourcepos;
    item.data.borrow_mut().value = NodeValue::TaskItem(task);
    if let Some(parent) = item.parent()
        && let NodeValue::List(list) = &mut parent.data.borrow_mut().value
    {
        list.is_task_list = true;
    }
}

/// Puts the pair comrak consumed, with what followed it on its line, back in
/// front of the item's first paragraph.
fn literal_pair<'a>(
    arena: &'a comrak::Arena<'a>,
    item: comrak::nodes::Node<'a>,
    line: &str,
    open: usize,
    line_no: usize,
) {
    use comrak::nodes::NodeValue;
    let first = item
        .first_child()
        .filter(|child| matches!(child.data.borrow().value, NodeValue::Paragraph));
    let end = first
        .map(|p| p.data.borrow().sourcepos.start)
        .filter(|start| start.line == line_no && start.column > open + 3)
        .map_or(open + 3, |start| start.column - 1);
    let text = line.get(open..end).unwrap_or("[ ]").to_owned();
    let lead = arena.alloc(NodeValue::Text(text.into()).into());
    if let Some(paragraph) = first {
        paragraph.prepend(lead);
    } else {
        let paragraph = arena.alloc(NodeValue::Paragraph.into());
        paragraph.append(lead);
        item.prepend(paragraph);
    }
}

/// A hard break's spaces end the line; the spaces and tabs before them up to a
/// tab stay text, as GFM reads them and 0.1 kept them (carve#7027).
fn tabbed_break<'a>(arena: &'a comrak::Arena<'a>, node: comrak::nodes::Node<'a>, lines: &[&str]) {
    let line = node.data.borrow().sourcepos.start.line;
    let Some(before) = lines
        .get(line.saturating_sub(1))
        .map(|line| line.trim_end_matches(' '))
    else {
        return;
    };
    if !before.ends_with('\t') {
        return;
    }
    let kept = before.trim_end_matches([' ', '\t']);
    let tail = &before[kept.len()..];
    let text = comrak::nodes::NodeValue::Text(tail.to_owned().into());
    node.insert_before(arena.alloc(text.into()));
}

/// The 0.1 alert boundary (carve#7027): a top-level quote whose first line is
/// `>`, spaces or tabs, an unescaped `[!KIND]` and no hard break, with a later
/// line that holds content.
fn alert_eligible(node: comrak::nodes::Node<'_>, lines: &[&str]) -> bool {
    let top_level = node.parent().is_some_and(|parent| {
        matches!(
            parent.data.borrow().value,
            comrak::nodes::NodeValue::Document
        )
    });
    if !top_level {
        return false;
    }
    let pos = node.data.borrow().sourcepos;
    let Some(first) = lines
        .get(pos.start.line.saturating_sub(1))
        .and_then(|line| line.get(pos.start.column.saturating_sub(1)..))
    else {
        return false;
    };
    let Some(tag) = first
        .strip_prefix('>')
        .map(|rest| rest.trim_start_matches([' ', '\t']))
        .and_then(|rest| rest.strip_prefix("[!"))
        .and_then(|rest| rest.split_once(']'))
    else {
        return false;
    };
    let (kind, tail) = tag;
    let known = matches!(kind, "NOTE" | "TIP" | "IMPORTANT" | "WARNING" | "CAUTION");
    let plain_end = tail
        .trim_end_matches('\r')
        .chars()
        .all(|c| c == ' ' || c == '\t')
        && !tail.trim_end_matches('\r').ends_with("  ");
    let body = (pos.start.line..pos.end.line)
        .filter_map(|at| lines.get(at))
        .any(|line| {
            let line = line.trim_start_matches([' ', '\t']);
            let line = line
                .strip_prefix('>')
                .map_or(line, |rest| rest.strip_prefix([' ', '\t']).unwrap_or(rest));
            !line.trim().is_empty()
        });
    known && plain_end && body
}

/// Comrak can leave a thematic line as paragraph text after consuming an
/// immediately preceding reference definition. The line still obeys GFM's
/// thematic-break grammar, regardless of the definition that preceded it.
fn orphan_thematic(node: comrak::nodes::Node<'_>, lines: &[&str]) -> bool {
    let data = node.data.borrow();
    let pos = data.sourcepos;
    let Some(line) = lines.get(pos.end.line.saturating_sub(1)) else {
        return false;
    };
    let is_only_text = node.first_child().is_some_and(|child| {
        child.next_sibling().is_none()
            && matches!(&child.data.borrow().value, comrak::nodes::NodeValue::Text(value) if value == line.trim())
    });
    if !is_only_text {
        return false;
    }
    let spaces = line.bytes().take_while(|&b| b == b' ').count();
    if spaces > 3 {
        return false;
    }
    let mut mark = None;
    let mut count = 0;
    for c in line[spaces..].chars() {
        if c == ' ' || c == '\t' {
            continue;
        }
        if !matches!(c, '-' | '*' | '_') {
            return false;
        }
        if mark.is_some_and(|m| m != c) {
            return false;
        }
        mark = Some(c);
        count += 1;
    }
    count >= 3
}

fn node_id(node: comrak::nodes::Node<'_>) -> usize {
    std::ptr::from_ref(node) as usize
}

fn paired_abbreviation_tags(
    nodes: &[comrak::nodes::Node<'_>],
    gfm: bool,
) -> std::collections::HashSet<usize> {
    use comrak::nodes::NodeValue;
    let mut paired = std::collections::HashSet::new();
    if !gfm {
        return paired;
    }
    let mut opens: std::collections::HashMap<usize, Vec<usize>> = std::collections::HashMap::new();
    for &node in nodes {
        let value = node.data.borrow();
        let NodeValue::HtmlInline(text) = &value.value else {
            continue;
        };
        if !is_abbr_tag(text) {
            continue;
        }
        let Some(parent) = node.parent() else {
            continue;
        };
        let parent = node_id(parent);
        if is_abbr_close(text) {
            if let Some(open) = opens.get_mut(&parent).and_then(Vec::pop) {
                paired.insert(open);
                paired.insert(node_id(node));
            }
        } else if !text.trim_end().ends_with("/>") {
            opens.entry(parent).or_default().push(node_id(node));
        }
    }
    paired
}

fn is_abbr_tag(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    is_abbr_close(text)
        || lower
            .strip_prefix("<abbr")
            .and_then(|tail| tail.chars().next())
            .is_some_and(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c' | '>' | '/'))
}

fn is_abbr_close(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower
        .strip_prefix("</abbr")
        .and_then(|tail| tail.strip_suffix('>'))
        .is_some_and(|space| {
            space
                .bytes()
                .all(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0c))
        })
}

/// comrak's tree of `input`, and the rewritten text it read when
/// [`reread::Keys`] or the pipe rewrite changed the input.
struct Reread<'a> {
    root: &'a comrak::nodes::AstNode<'a>,
    text: Option<String>,
    keys: reread::Keys,
    pipe: Option<char>,
}

impl Reread<'_> {
    /// `text` of the rewritten input with every key read back, for evidence
    /// scanned from the source rather than the tree.
    fn read_back(&self, text: &str) -> Option<String> {
        let keyed = self.keys.read_back(text);
        let pipe = self
            .pipe
            .filter(|&k| keyed.as_deref().unwrap_or(text).contains(k));
        match (keyed, pipe) {
            (keyed, Some(key)) => Some(keyed.as_deref().unwrap_or(text).replace(key, "|")),
            (keyed, None) => keyed,
        }
    }
}

fn read_document<'a>(
    arena: &'a comrak::Arena<'a>,
    input: &str,
    options: &comrak::Options<'_>,
    marker: &str,
    gfm: bool,
) -> Reread<'a> {
    let cell_notes = gfm
        .then(|| cell_note_keys::rewrite(input, options))
        .flatten();
    let input = cell_notes.as_ref().map_or(input, |(text, _)| text.as_str());
    let isolate = options
        .extension
        .autolink
        .then(|| reread::isolate::rewrite(input))
        .flatten();
    let input = isolate.as_ref().map_or(input, |(text, _)| text.as_str());
    let pipes = reread::pipes::rewrite(input);
    let first = pipes.as_ref().map_or(input, |(text, _)| text.as_str());
    let mut root = comrak::parse_document(arena, first, options);
    let tilde = (options.extension.strikethrough && first.contains('~'))
        .then(|| tildes::reread(arena, root, first, options))
        .flatten()
        .map(|(tree, text)| {
            root = tree;
            text
        });
    let tick = {
        let current = tilde.as_deref().unwrap_or(first);
        current
            .contains('`')
            .then(|| backticks::reread(arena, root, current, options))
            .flatten()
    };
    let tilde = match tick {
        Some((tree, text)) => {
            root = tree;
            Some(text)
        }
        None => tilde,
    };
    let first = tilde.as_deref().unwrap_or(first);
    let keys = reread::Keys::new(marker);
    let second = keys.rewrite(first, root);
    if let Some(text) = &second {
        root = comrak::parse_document(arena, text, options);
    }
    let current = second.as_deref().unwrap_or(first);
    let mask = gfm
        .then(|| control_url::mask_split_urls(current, root))
        .flatten();
    let parsed = mask.as_ref().map_or(current, control_url::Mask::text);
    if mask.is_some() {
        root = comrak::parse_document(arena, parsed, options);
    }
    if let Some(tree) = math_pairing::reread(arena, root, parsed, options) {
        root = tree;
    }
    if let Some(text) = &second {
        keys.settle(arena, text, root);
    }
    let pipe = pipes.as_ref().map(|&(_, key)| key);
    if let Some(key) = pipe {
        reread::pipes::settle(root, key);
    }
    if let Some(mask) = mask {
        mask.restore(root);
    }
    let mut text = second.or(tilde).or_else(|| pipes.map(|(text, _)| text));
    if let Some((_, key)) = isolate {
        reread::isolate::settle(root, key);
        text = text.map(|text| reread::isolate::restored(&text, key));
    }
    if let Some((_, key)) = cell_notes {
        cell_note_keys::settle(root, key);
        text = text.map(|text| text.replace(key, "\\|"));
    }
    Reread {
        root,
        text,
        keys,
        pipe,
    }
}

/// A footnote reference in image text is the text the author wrote: the alt
/// keeps it, as the 0.1 importer kept the image scalar (carve#7052). `around` is
/// the nearest image or table cell around the reference.
fn image_note<'a>(
    arena: &'a comrak::Arena<'a>,
    (node, around): (
        &'a comrak::nodes::AstNode<'a>,
        Option<&'a comrak::nodes::AstNode<'a>>,
    ),
    name: &str,
    (read, lines): (&str, &[&str]),
    counts: &mut std::collections::HashMap<String, u32>,
    cell_note_labels: &mut Option<std::collections::HashSet<String>>,
) {
    use comrak::nodes::NodeValue;
    if !around.is_some_and(is_image) {
        if around.is_some() {
            cell_note(arena, node, name, read, counts, cell_note_labels);
        }
        return;
    }
    let pos = node.data.borrow().sourcepos;
    let line = lines.get(pos.start.line.saturating_sub(1));
    let text = line
        .filter(|_| pos.start.line == pos.end.line)
        .and_then(|l| l.get(pos.start.column.saturating_sub(1)..pos.end.column))
        .map_or_else(|| format!("[^{name}]"), str::to_string);
    node.insert_before(arena.alloc(NodeValue::Text(text.into()).into()));
    node.detach();
    *counts.entry(name.to_string()).or_default() += 1;
}

/// Only an escaped pipe puts `|` in a cell's label; the reference stays text
/// unless a definition has the label (carve-rs#5181, carve#7386).
fn cell_note<'a>(
    arena: &'a comrak::Arena<'a>,
    node: &'a comrak::nodes::AstNode<'a>,
    name: &str,
    read: &str,
    counts: &mut std::collections::HashMap<String, u32>,
    cell_note_labels: &mut Option<std::collections::HashSet<String>>,
) {
    use comrak::nodes::NodeValue;
    if !name.contains('|') || name.contains("\\|") {
        return;
    }
    let labels = cell_note_labels
        .get_or_insert_with(|| cell_note_labels_of(read, node.ancestors().last().unwrap_or(node)));
    if !labels.contains(&label_fold(name))
        && !labels.contains(&label_fold(&name.replace('|', "\\|")))
    {
        node.insert_before(arena.alloc(NodeValue::Text(format!("[^{name}]").into()).into()));
        node.detach();
        *counts.entry(name.to_string()).or_default() += 1;
    }
}

fn label_fold(label: &str) -> String {
    super::gfm::case_fold(&label.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// The folded labels of the note definitions, which a table cell's reference
/// can match (carve-js `gfmTableLabels`).
fn cell_note_labels_of<'a>(
    read: &str,
    root: &'a comrak::nodes::AstNode<'a>,
) -> std::collections::HashSet<String> {
    note_definition_labels(read, root)
        .into_iter()
        .map(|(start, end)| label_fold(&read[start..end]))
        .collect()
}

/// The byte ranges of the labels of those note definitions. A note definition
/// interrupts a paragraph (carve#7386), but a line comrak reads as a
/// paragraph continuation, code or raw HTML is none.
fn note_definition_labels<'a>(
    read: &str,
    root: &'a comrak::nodes::AstNode<'a>,
) -> Vec<(usize, usize)> {
    use comrak::nodes::NodeValue;
    let mut text = std::collections::HashSet::new();
    for node in root.descendants() {
        let data = node.data.borrow();
        let pos = data.sourcepos;
        match data.value {
            NodeValue::CodeBlock(_) | NodeValue::HtmlBlock(_) => {
                text.extend(pos.start.line..=pos.end.line);
            }
            NodeValue::Paragraph => text.extend(pos.start.line + 1..=pos.end.line),
            _ => {}
        }
    }
    let base = read.as_ptr() as usize;
    let mut labels = Vec::new();
    for (at, line) in read.lines().enumerate() {
        if text.contains(&(at + 1)) {
            continue;
        }
        let mut content = line.trim_start();
        // A definition may stand on a quote, list or note marker line.
        loop {
            if let Some(after) = content
                .strip_prefix('>')
                .or_else(|| super::gfm::list_marker(content))
            {
                content = after.trim_start();
            } else if let Some(label) = super::gfm::note_label(content) {
                let start = label.as_ptr() as usize - base;
                labels.push((start, start + label.len()));
                content = content[label.len() + "[^]:".len()..].trim_start();
            } else {
                break;
            }
        }
    }
    labels
}

/// cmark-gfm writes no note that nothing references.
fn drop_image_notes<'a>(
    root: &'a comrak::nodes::AstNode<'a>,
    counts: &std::collections::HashMap<String, u32>,
) {
    use comrak::nodes::NodeValue;
    if counts.is_empty() {
        return;
    }
    let notes: Vec<_> = root.children().collect();
    for note in notes {
        let unreferenced = match &note.data.borrow().value {
            NodeValue::FootnoteDefinition(def) => counts
                .get(&def.name)
                .is_some_and(|&n| n >= def.total_references),
            _ => false,
        };
        if unreferenced {
            note.detach();
        }
    }
}

/// cmark-gfm keeps the first definition of a note label; comrak keeps the
/// last and leaves the others in place with no reference, where the notes
/// section would swallow every block after them.
fn drop_repeated_notes<'a>(root: &'a comrak::nodes::AstNode<'a>) {
    use comrak::nodes::NodeValue;
    let mut first = std::collections::HashMap::new();
    let mut kept = Vec::new();
    for node in root.children() {
        let NodeValue::FootnoteDefinition(def) = &node.data.borrow().value else {
            continue;
        };
        let name = super::gfm::case_fold(&def.name);
        if def.total_references == 0 {
            first.entry(name).or_insert(node);
        } else {
            kept.push((name, node));
        }
    }
    if first.is_empty() {
        return;
    }
    for (name, node) in kept {
        if let Some(&authored) = first.get(&name) {
            let label = match &authored.data.borrow().value {
                NodeValue::FootnoteDefinition(def) => def.name.clone(),
                _ => continue,
            };
            if let NodeValue::FootnoteDefinition(def) = &mut node.data.borrow_mut().value {
                def.name.clone_from(&label);
            }
            rename_references(root, &name, &label);
            for child in node.children().collect::<Vec<_>>() {
                child.detach();
            }
            for child in authored.children().collect::<Vec<_>>() {
                node.append(child);
            }
        }
    }
    for node in root.children().collect::<Vec<_>>() {
        let stray = matches!(
            &node.data.borrow().value,
            NodeValue::FootnoteDefinition(def) if def.total_references == 0
        );
        if stray {
            node.detach();
        }
    }
}

fn rename_references<'a>(root: &'a comrak::nodes::AstNode<'a>, folded: &str, label: &str) {
    use comrak::nodes::NodeValue;
    for node in root.descendants() {
        if let NodeValue::FootnoteReference(note) = &mut node.data.borrow_mut().value
            && super::gfm::case_fold(&note.name) == folded
        {
            note.name = label.to_string();
        }
    }
}

/// GFM lets an autolink bind inside link text; the outer link keeps its
/// destination and the inner one becomes its content (C2-I-071, carve#7039).
/// A later bracket pair can make comrak nest ordinary links; there the inner
/// link wins and the outer source stays literal (carve-rs#5396).
fn flatten_nested_links<'a>(
    arena: &'a comrak::Arena<'a>,
    root: &'a comrak::nodes::AstNode<'a>,
    read: &str,
) {
    use comrak::nodes::NodeValue;
    let is_media = |n: &'a comrak::nodes::AstNode<'a>| {
        matches!(
            n.data.borrow().value,
            NodeValue::Link(_) | NodeValue::Image(_)
        )
    };
    let nested: Vec<_> = enclosing(root, is_media)
        .filter(|(n, media)| media.is_some() && matches!(n.data.borrow().value, NodeValue::Link(_)))
        .map(|(n, _)| n)
        .collect();
    if nested.is_empty() {
        return;
    }
    let starts: Vec<usize> = std::iter::once(0)
        .chain(read.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    for link in nested {
        if let Some(outer) = link.parent()
            && matches!(outer.data.borrow().value, NodeValue::Link(_))
            && restore_inner_link(arena, outer, link, read, &starts)
        {
            continue;
        }
        for child in link.children().collect::<Vec<_>>() {
            link.insert_before(child);
        }
        link.detach();
    }
}

/// A later bracket pair reopens link matching in GFM. Comrak can instead
/// attach the outer destination, so keep its source delimiters as text.
fn restore_inner_link<'a>(
    arena: &'a comrak::Arena<'a>,
    outer: &'a comrak::nodes::AstNode<'a>,
    inner: &'a comrak::nodes::AstNode<'a>,
    read: &str,
    starts: &[usize],
) -> bool {
    use comrak::nodes::NodeValue;
    let children: Vec<_> = outer.children().collect();
    if !children.iter().any(|&child| std::ptr::eq(child, inner)) {
        return false;
    }
    let pos = outer.data.borrow().sourcepos;
    let Some(last) = children.last().map(|child| child.data.borrow().sourcepos) else {
        return false;
    };
    let offset = |line: usize, column: usize| {
        starts
            .get(line.checked_sub(1)?)
            .and_then(|start| start.checked_add(column.checked_sub(1)?))
    };
    let inner_end = inner.data.borrow().sourcepos.end;
    let inner_start = inner.data.borrow().sourcepos.start;
    let ordinary_link = offset(inner_start.line, inner_start.column)
        .and_then(|at| read.as_bytes().get(at))
        == Some(&b'[');
    if !ordinary_link {
        return false;
    }
    let Some(later_start) =
        offset(inner_end.line, inner_end.column).and_then(|at| at.checked_add(1))
    else {
        return false;
    };
    let Some((start, end, content_end)) = offset(pos.start.line, pos.start.column)
        .zip(offset(pos.end.line, pos.end.column).and_then(|at| at.checked_add(1)))
        .zip(offset(last.end.line, last.end.column).and_then(|at| at.checked_add(1)))
        .map(|((start, end), content_end)| (start, end, content_end))
    else {
        return false;
    };
    let Some(prefix) = read.get(start..start.saturating_add(1)) else {
        return false;
    };
    let Some(suffix) = read.get(content_end..end) else {
        return false;
    };
    let later = read.get(later_start..content_end).unwrap_or("");
    if prefix != "[" || !suffix.starts_with(']') || !later.contains('[') || !later.contains(']') {
        return false;
    }
    outer.insert_before(arena.alloc(NodeValue::Text(prefix.to_owned().into()).into()));
    for child in children {
        outer.insert_before(child);
    }
    outer.insert_before(arena.alloc(NodeValue::Text(suffix.to_owned().into()).into()));
    outer.detach();
    true
}

/// Keeps every footnote reference in image text as the text the author wrote,
/// and one a table cell cannot hold as its text.
fn keep_image_notes<'a>(
    arena: &'a comrak::Arena<'a>,
    root: &'a comrak::nodes::AstNode<'a>,
    read: &str,
) {
    use comrak::nodes::NodeValue;
    if !read.contains("[^") {
        return;
    }
    let holds_text = |n: &'a comrak::nodes::AstNode<'a>| {
        matches!(
            n.data.borrow().value,
            NodeValue::Image(_) | NodeValue::TableCell
        )
    };
    let refs: Vec<_> = enclosing(root, holds_text)
        .filter_map(|(node, around)| match &node.data.borrow().value {
            NodeValue::FootnoteReference(note) => Some(((node, around), note.name.clone())),
            _ => None,
        })
        .collect();
    let mut notes = std::collections::HashMap::new();
    let mut cell_labels = None;
    let lines: Vec<&str> = read.split('\n').collect();
    for (place, name) in refs {
        image_note(
            arena,
            place,
            &name,
            (read, &lines),
            &mut notes,
            &mut cell_labels,
        );
    }
    drop_image_notes(root, &notes);
}

/// The authored link and image destinations, held apart from comrak, whose
/// HTML writer percent-encodes every URL. The importer keeps a destination as
/// written and encodes only what Carve cannot spell there (carve#7043, the 0.1
/// `encode_markdown_destination`).
struct Destinations {
    key: String,
    values: Vec<String>,
}

#[derive(Clone, Copy)]
enum Autolink {
    Angle,
    Literal,
}

impl Destinations {
    fn new(marker: &str) -> Self {
        Self {
            key: format!("{marker}dest"),
            values: Vec::new(),
        }
    }

    /// Holds every link and image destination that the HTML writes.
    fn held<'a>(mut self, root: &'a comrak::nodes::AstNode<'a>, read: &str) -> Self {
        let starts: Vec<usize> = std::iter::once(0)
            .chain(read.match_indices('\n').map(|(at, _)| at + 1))
            .collect();
        let at = |line: usize, column: usize| {
            starts
                .get(line.checked_sub(1)?)?
                .checked_add(column.checked_sub(1)?)
        };
        for super::gfm::Outer { node, in_cell, .. } in super::gfm::outer_media(root) {
            let pos = node.data.borrow().sourcepos;
            let start = at(pos.start.line, pos.start.column);
            let end = at(pos.end.line, pos.end.column);
            let opener = start.and_then(|s| read.as_bytes().get(s));
            let autolink = match opener {
                Some(b'[' | b'!') => None,
                Some(b'<') => Some(Autolink::Angle),
                _ => Some(Autolink::Literal),
            };
            if autolink.is_none()
                && let Some((s, e)) = start.zip(end)
            {
                Self::untrim(node, read, s, e);
            }
            self.hold(node, autolink, in_cell);
        }
        self
    }

    fn untrim<'a>(node: &'a comrak::nodes::AstNode<'a>, read: &str, start: usize, end: usize) {
        use comrak::nodes::NodeValue;
        if !read.get(start..=end).is_some_and(|r| r.contains('<')) {
            return;
        }
        let mut data = node.data.borrow_mut();
        if let NodeValue::Link(link) | NodeValue::Image(link) = &mut data.value
            && let Some(url) = angles::untrimmed(read, start, end, &link.url)
        {
            link.url = url;
        }
    }

    /// Swaps the node's URL for a key that comrak writes unchanged.
    fn hold<'a>(
        &mut self,
        node: &'a comrak::nodes::AstNode<'a>,
        autolink: Option<Autolink>,
        in_table: bool,
    ) {
        use comrak::nodes::NodeValue;
        let mut data = node.data.borrow_mut();
        let (NodeValue::Link(link) | NodeValue::Image(link)) = &mut data.value else {
            return;
        };
        let value = match autolink {
            Some(Autolink::Literal) => literal_autolink_destination(&link.url, in_table),
            Some(Autolink::Angle) => angle_autolink_destination(&link.url, in_table),
            None => authored_destination(&link.url, in_table),
        };
        link.url = format!("{}{}z", self.key, self.values.len());
        let escaped = if value.contains(['&', '<', '>', '"']) {
            escape(&value)
        } else {
            value
        };
        self.values.push(escaped);
    }

    /// The HTML with each key back to its destination.
    fn restore(&self, html: &str) -> String {
        if self.values.is_empty() {
            return html.to_string();
        }
        let mut out = String::with_capacity(html.len());
        let mut at = 0;
        for (pos, _) in html.match_indices(self.key.as_str()) {
            let tail = html.get(pos + self.key.len()..).unwrap_or_default();
            let digits = tail.bytes().take_while(u8::is_ascii_digit).count();
            let value = tail
                .get(..digits)
                .and_then(|d| d.parse::<usize>().ok())
                .filter(|_| tail.as_bytes().get(digits) == Some(&b'z'))
                .and_then(|n| self.values.get(n));
            if let (Some(value), Some(before)) = (value, html.get(at..pos)) {
                out.push_str(before);
                out.push_str(value);
                at = pos + self.key.len() + digits + 1;
            }
        }
        out.push_str(html.get(at..).unwrap_or_default());
        out
    }
}

/// A literal autolink's URL as carve-js writes it: a bracket after an even run
/// of backslashes is encoded too.
fn literal_autolink_destination(url: &str, in_table: bool) -> String {
    let mut out = String::with_capacity(url.len());
    let mut slashes = 0;
    for ch in url.chars() {
        match ch {
            '[' if slashes % 2 == 0 => out.push_str("%5B"),
            ']' if slashes % 2 == 0 => out.push_str("%5D"),
            c => push_autolink_char(&mut out, c, in_table),
        }
        slashes = if ch == '\\' { slashes + 1 } else { 0 };
    }
    out
}

/// An angle autolink keeps its authored brackets (carve#7476).
fn angle_autolink_destination(url: &str, in_table: bool) -> String {
    let mut out = String::with_capacity(url.len());
    for ch in url.chars() {
        push_autolink_char(&mut out, ch, in_table);
    }
    out
}

/// 0.1 encoded every space, a non-ASCII one included (carve-js#5844).
fn push_autolink_char(out: &mut String, ch: char, in_table: bool) {
    if ch.is_control() || ch.is_whitespace() || (in_table && ch == '|') {
        percent_encode(out, ch);
    } else {
        out.push(ch);
    }
}

fn percent_encode(out: &mut String, ch: char) {
    use std::fmt::Write as _;
    let mut buffer = [0; 4];
    for byte in ch.encode_utf8(&mut buffer).bytes() {
        let _ = write!(out, "%{byte:02X}");
    }
}

/// Spaces, tabs and control characters have no spelling in a destination; a
/// pipe in a table cell stays encoded as before.
pub(super) fn authored_destination(url: &str, in_table: bool) -> String {
    let mut out = String::with_capacity(url.len());
    for ch in url.chars() {
        if ch == ' ' || ch.is_control() || (in_table && ch == '|') {
            percent_encode(&mut out, ch);
        } else {
            out.push(ch);
        }
    }
    out
}

fn markdown_body_options(input: &str, gfm: bool) -> comrak::Options<'static> {
    let mut options = markdown_options(input, gfm);
    let start = input.strip_prefix('\u{feff}').unwrap_or(input);
    // A rejected leading fence remains Markdown, including its first
    // thematic break. Comrak must not claim it as frontmatter.
    if start.starts_with("---") || start.starts_with("+++") {
        options.extension.front_matter_delimiter = None;
    }
    options
}

/// The directory link audit must parse the same body the hub imports. It uses
/// Comrak's frontmatter option for accepted mappings and reads rejected fence
/// candidates as Markdown, preserving their authored link destinations.
pub(super) fn directory_markdown_options(input: &str) -> comrak::Options<'static> {
    let start = input.strip_prefix('\u{feff}').unwrap_or(input);
    if (start.starts_with("---") || start.starts_with("+++")) && split_frontmatter(input).is_none()
    {
        markdown_body_options(input, true)
    } else {
        markdown_options(input, true)
    }
}

/// Each dollar math span as the 0.1 rules read it (carve#7155).
fn rewrite_math<'a>(
    arena: &'a comrak::Arena<'a>,
    root: comrak::nodes::Node<'a>,
    text: &str,
    options: &comrak::Options<'_>,
) {
    use comrak::nodes::NodeValue;
    let mut plain = options.clone();
    plain.extension.math_dollars = false;
    plain.extension.math_code = false;
    let starts: Vec<usize> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    let spans: Vec<_> = enclosing(root, |n| n.data.borrow().value.block())
        .filter(|(node, _)| matches!(node.data.borrow().value, NodeValue::Math(_)))
        .collect();
    for (node, block) in spans {
        match block.and_then(|block| dollar_math::formula(node, block, text, &starts)) {
            // Read again as inline Markdown without math.
            Some(dollar_math::Formula::Text(source)) => {
                let doc = comrak::parse_document(arena, &source, &plain);
                let inline = doc
                    .first_child()
                    .filter(|p| matches!(p.data.borrow().value, NodeValue::Paragraph));
                for child in inline.iter().flat_map(|p| p.children().collect::<Vec<_>>()) {
                    child.detach();
                    node.insert_before(child);
                }
            }
            Some(dollar_math::Formula::Math { display, value }) => {
                let html = NodeValue::HtmlInline(math_html(display, &value));
                node.insert_before(arena.alloc(html.into()));
            }
            None => continue,
        }
        node.detach();
    }
}

/// Math as the Carve render spells it, which the HTML importer reads back as a typed formula.
fn math_html(display: bool, value: &str) -> String {
    if display {
        format!(r#"<span class="math display">\[{}\]</span>"#, escape(value))
    } else {
        format!(r#"<span class="math inline">\({}\)</span>"#, escape(value))
    }
}

/// `CommonMark` reads CR and CRLF as line endings, so no node keeps a CR (carve-rs#4640).
/// A reread may change byte widths elsewhere; the guarded `\(` pairs retain
/// their order, so carry their positions to the source used for references.
fn mapped_shields(before: &str, after: &str, shields: &[usize]) -> Vec<usize> {
    if shields.is_empty() || before == after {
        return shields.to_vec();
    }
    let old: Vec<_> = before.match_indices("\\(").map(|(at, _)| at).collect();
    let new: Vec<_> = after.match_indices("\\(").map(|(at, _)| at).collect();
    if old.len() != new.len() {
        return Vec::new();
    }
    shields
        .iter()
        .filter_map(|at| {
            old.binary_search(at)
                .ok()
                .and_then(|index| new.get(index).copied())
        })
        .collect()
}

fn lf_endings(input: &str) -> std::borrow::Cow<'_, str> {
    if input.contains('\r') {
        std::borrow::Cow::Owned(input.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        std::borrow::Cow::Borrowed(input)
    }
}

/// A closed frontmatter at the start, after at most one U+FEFF: the format,
/// the text between the fences and the input after the closer. The hub reads
/// it instead of comrak, which misses a closer on the opener's next line,
/// blanks after the opener and CR line endings (carve-rs#4633). A bare fence
/// claims the block only when its body has a mapping shape (carve#2799); a
/// typed `---` opener with a supported Markdown name claims it whatever the
/// body (carve#7197). Carve source parsing has a wider set of names.
fn split_frontmatter(input: &str) -> Option<(String, String, &str)> {
    fn line(text: &str) -> (&str, &str) {
        let end = text.find(['\r', '\n']).unwrap_or(text.len());
        let (line, rest) = text.split_at(end);
        let rest = rest
            .strip_prefix("\r\n")
            .or_else(|| rest.strip_prefix(['\r', '\n']))
            .unwrap_or(rest);
        (line, rest)
    }
    let is_fence = |l: &str, d: &str| {
        l.strip_prefix(d)
            .is_some_and(|r| r.trim_matches([' ', '\t']).is_empty())
    };
    let start = input.strip_prefix('\u{feff}').unwrap_or(input);
    let (opener, mut rest) = line(start);
    let (delimiter, format, typed) = if is_fence(opener, "+++") {
        ("+++", "toml".to_string(), false)
    } else {
        let typed = crate::block::shapes::typed_frontmatter_opener(opener);
        let format = crate::block::shapes::frontmatter_opener(opener)?;
        if typed && !matches!(format.as_str(), "yaml" | "toml" | "json") {
            return None;
        }
        ("---", format, typed)
    };
    if opener.len() == start.len() {
        return None;
    }
    let mut value = String::new();
    let mut mapping = (typed || delimiter == "+++").then_some(true);
    while !rest.is_empty() {
        let (l, after) = line(rest);
        if is_fence(l, delimiter) {
            return mapping.unwrap_or(false).then_some((format, value, after));
        }
        if mapping.is_none() {
            mapping = mapping_shape_line(l, &format);
        }
        value.push_str(l);
        value.push('\n');
        rest = after;
    }
    None
}

/// The shape test of carve#2799: ignore leading blank and comment lines, then
/// inspect the first content line at column zero. This is deliberately not a
/// full YAML or TOML parse; malformed values still count as metadata.
fn mapping_shape_line(line: &str, format: &str) -> Option<bool> {
    match line.as_bytes().first().copied() {
        None | Some(b'#') => return None,
        Some(b' ' | b'\t') => {
            let trimmed = line.trim_start_matches([' ', '\t']);
            return (!trimmed.is_empty() && !trimmed.starts_with('#')).then_some(false);
        }
        _ => {}
    }
    Some(match format {
        "yaml" => yaml_mapping_shape(line),
        "toml" => toml_mapping_shape(line),
        _ => false,
    })
}

fn yaml_mapping_shape(first: &str) -> bool {
    let key_end = match first.as_bytes().first().copied() {
        Some(quote @ (b'\'' | b'"')) => match quoted_key_end(first.as_bytes(), quote) {
            Some(end) => end,
            None => return false,
        },
        Some(b'-' | b'[' | b'{' | b'#') | None => return false,
        _ => first.find(':').unwrap_or(first.len()),
    };
    first.as_bytes().get(key_end) == Some(&b':')
        && matches!(first.as_bytes().get(key_end + 1), None | Some(b' ' | b'\t'))
}

fn quoted_key_end(bytes: &[u8], quote: u8) -> Option<usize> {
    let mut at = 1;
    while let Some(&current) = bytes.get(at) {
        let next = bytes.get(at + 1);
        let escaped = (quote == b'"' && current == b'\\' && next.is_some())
            || (quote == b'\'' && current == b'\'' && next == Some(&quote));
        if escaped {
            at += 2;
        } else if current == quote {
            break;
        } else {
            at += 1;
        }
    }
    (bytes.get(at) == Some(&quote)).then_some(at + 1)
}

fn toml_mapping_shape(first: &str) -> bool {
    if first.starts_with('[') {
        return true;
    }
    first.find('=').is_some_and(|at| {
        let key = first[..at].trim_end_matches([' ', '\t']);
        !key.is_empty() && !key.starts_with([' ', '\t'])
    })
}

/// Every list opening tag of the library HTML is a list of the tree in
/// document order: raw HTML went into placeholders and text is escaped. Each
/// tight one gets `data-carve-tight` (C2-M-033).
fn mark_tight(html: &str, tight: &[bool]) -> String {
    let mut out = String::with_capacity(html.len() + tight.len() * 20);
    let mut flags = tight.iter();
    let mut done = 0;
    // One pass: a find per tag kind rescans to the end when that kind never occurs (carve-rs#5288).
    for (at, _) in html.match_indices('<') {
        let name = html.as_bytes().get(at + 1..at + 3);
        if !matches!(name, Some(b"ul" | b"ol")) {
            continue;
        }
        out.push_str(&html[done..at + 3]);
        if flags.next().copied().unwrap_or(false) {
            out.push_str(r#" data-carve-tight="""#);
        }
        done = at + 3;
    }
    out.push_str(&html[done..]);
    out
}

/// A GitHub alert, a quote whose first line is `[!KIND]` alone, is the
/// admonition the 0.1 importer made of it (C2-A-066).
fn alert<'a>(arena: &'a comrak::Arena<'a>, quote: comrak::nodes::Node<'a>) {
    use comrak::nodes::{NodeHtmlBlock, NodeValue};
    let Some(first) = quote.first_child() else {
        return;
    };
    if !matches!(first.data.borrow().value, NodeValue::Paragraph) {
        return;
    }
    let Some(lead) = first.first_child() else {
        return;
    };
    let kind = match &lead.data.borrow().value {
        NodeValue::Text(text) => match text.as_ref() {
            "[!NOTE]" => "note",
            "[!TIP]" => "tip",
            "[!IMPORTANT]" => "info",
            "[!WARNING]" => "warning",
            "[!CAUTION]" => "danger",
            _ => return,
        },
        _ => return,
    };
    let after = lead.next_sibling();
    match after.as_ref().map(|n| n.data.borrow().value.clone()) {
        None => first.detach(),
        // A hard break after the tag keeps the quote, as 0.1 did (carve#7027).
        Some(NodeValue::SoftBreak) => {
            lead.detach();
            if let Some(n) = after {
                n.detach();
            }
        }
        Some(_) => return,
    }
    let block =
        |literal: String| arena.alloc(NodeValue::HtmlBlock(NodeHtmlBlock::new(literal)).into());
    quote.insert_before(block(format!("<aside class=\"admonition {kind}\">\n")));
    let children: Vec<_> = quote.children().collect();
    for child in children {
        quote.insert_before(child);
    }
    quote.insert_before(block("</aside>\n".into()));
    quote.detach();
}

/// An empty Djot code event has no Carve spelling: a lone backtick stays text,
/// a longer one is dropped as C2-M-069 drops empty code (carve-js#5823, carve-rs#5218).
fn record_terminal_note_attribute<'s>(
    notes: &mut djot_notes::Notes,
    parser: &mut std::iter::Peekable<
        impl Iterator<Item = (crate::jotdown::Event<'s>, std::ops::Range<usize>)>,
    >,
    event: &crate::jotdown::Event<'s>,
    span: &std::ops::Range<usize>,
    source: &str,
) {
    use crate::jotdown::{Container, Event};
    if notes.inside_note()
        && let Event::Attributes(attrs) = event
        && attrs.unique_pairs().next().is_some()
        && matches!(parser.peek(), Some((Event::End(Container::Paragraph), _)))
        && source[source[..span.start].rfind('\n').map_or(0, |at| at + 1)..span.start]
            .trim()
            .is_empty()
    {
        notes.dropped_groups.push(span.start);
    }
}

fn next_djot_event<'s>(
    notes: &mut djot_notes::Notes,
    parser: &mut std::iter::Peekable<
        impl Iterator<Item = (crate::jotdown::Event<'s>, std::ops::Range<usize>)>,
    >,
    source: &'s str,
    space_marker: Option<&str>,
    comment_ends: &[usize],
) -> Option<crate::jotdown::Event<'s>> {
    use crate::jotdown::{Container, Event};
    let (mut event, span) = loop {
        let (event, span) = parser.next()?;
        if matches!(event, Event::Start(Container::Verbatim, _))
            && matches!(parser.peek(), Some((Event::End(Container::Verbatim), _)))
            && source.get(span.clone()) != Some("`")
        {
            parser.next();
            continue;
        }
        break (event, span);
    };
    record_terminal_note_attribute(notes, parser, &event, &span, source);
    notes.see(&event, &span, source);
    let refused_indent = match &event {
        Event::Str(text) if text.starts_with('>') => rejected_crlf_indent(source, span.start),
        _ => None,
    };
    if let Event::Str(text) = &mut event
        && text.starts_with('>')
        && let Some(prefix) = refused_indent
    {
        *text = format!("{prefix}{text}").into();
    }
    djot_space::mark_text(
        &mut event,
        source,
        span.start,
        space_marker,
        comment_ends,
        refused_indent.is_some(),
    );
    if matches!(event, Event::Start(Container::Verbatim, _))
        && matches!(parser.peek(), Some((Event::End(Container::Verbatim), _)))
    {
        parser.next();
        return Some(Event::Str(source[span].into()));
    }
    Some(event)
}

/// Djot keeps the authored indentation of a refused attribute's quoted CRLF
/// continuation as text. The block reader has already removed that prefix.
fn rejected_crlf_indent(source: &str, at: usize) -> Option<&str> {
    let head = source.get(..at)?;
    let lines = head.trim_end_matches([' ', '\t']);
    let prefix = head.get(lines.len()..)?;
    let before = lines.strip_suffix("\r\n")?;
    if prefix.is_empty() {
        return None;
    }
    let previous = before.rsplit('\n').next()?;
    rejected_list_comment(previous).then_some(prefix)
}

fn rejected_list_comment(previous: &str) -> bool {
    let mut line = previous.trim_start();
    while let Some(rest) = line.strip_prefix('>') {
        line = rest.trim_start();
    }
    let Some(marker_end) = line.find(char::is_whitespace) else {
        return false;
    };
    let (marker, body) = line.split_at(marker_end);
    let bullet = matches!(marker, "-" | "+" | "*");
    let ordered = marker
        .strip_suffix('.')
        .or_else(|| marker.strip_suffix(')'))
        .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()));
    let body = body.trim_start();
    (bullet || ordered) && body.starts_with("{%") && !body.contains("%}")
}

/// The jotdown events with offsets: word attributes on the 0.1.17 word (carve#7055),
/// unresolved references rewritten (carve-js#5909).
fn djot_events<'a>(
    input: &'a str,
    losses: Option<&'a std::cell::RefCell<Vec<bool>>>,
    dropped: Option<&'a std::cell::RefCell<Vec<usize>>>,
) -> Box<dyn Iterator<Item = (crate::jotdown::Event<'a>, std::ops::Range<usize>)> + 'a> {
    let mut parser = crate::jotdown::Parser::new(input);
    if let Some(dropped) = dropped {
        parser.record_dropped_attributes(dropped);
    }
    let unresolved = input.contains("][") || nested_brackets(input);
    let headings = if unresolved {
        parser.heading_texts()
    } else {
        Vec::new()
    };
    let offsets = parser.into_offset_iter();
    if !djot_words::may_repair(input) {
        return if unresolved {
            Box::new(djot_unresolved::Stream::new(
                offsets, input, losses, headings,
            ))
        } else {
            Box::new(offsets)
        };
    }
    let events = djot_words::repair(offsets.collect(), input).into_iter();
    if unresolved {
        Box::new(djot_unresolved::Stream::new(
            events, input, losses, headings,
        ))
    } else {
        Box::new(events)
    }
}

/// A Djot link can contain another link without a reference tail. Such links
/// need the same HTML bridge as links with unresolved references.
fn nested_brackets(input: &str) -> bool {
    let mut depth = 0usize;
    let mut escaped = false;
    for byte in input.bytes() {
        if escaped {
            escaped = false;
            continue;
        }
        match byte {
            b'\\' => escaped = true,
            b'[' if depth > 0 => return true,
            b'[' => depth = 1,
            b']' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    false
}

fn push_djot_raw_inline(
    events: &mut Vec<crate::jotdown::Event<'_>>,
    format: &str,
    text: &str,
    inside_image: bool,
    raw_image_text_indices: &mut Vec<usize>,
) {
    use crate::jotdown::{Attributes, Container, Event};
    if inside_image {
        raw_image_text_indices.push(events.len());
        events.push(Event::Str(text.to_owned().into()));
        return;
    }
    let span = format!(
        r#"<span data-carve-raw="{}">{}</span>"#,
        escape(format),
        escape(text)
    );
    events.push(Event::Start(
        Container::RawInline {
            format: "html".into(),
        },
        Attributes::new(),
    ));
    events.push(Event::Str(span.into()));
    events.push(Event::End(Container::RawInline {
        format: "html".into(),
    }));
}

/// Djot to HTML with jotdown; raw content of every format is carried as in
/// Markdown, a start of 0 is kept (C2-B-041), and generated ids are
/// left out.
fn djot_html(input: &str, sink: &mut Sink) -> String {
    use crate::jotdown::{Attributes, Container, Event};
    let terminated = djot_terminated(input);
    let input = terminated.as_ref();
    let mut events = Vec::new();
    let mut section: Option<(Container<'_>, Attributes<'_>)> = None;
    // Per open section, whether its element is written.
    let mut wrapped: Vec<bool> = Vec::new();
    let mut has_section_carrier = false;
    // The index of a heading start whose section is not written, and that section.
    let mut bare_heading: Option<(usize, Container<'_>)> = None;
    let mut note_depth = 0usize;
    let has_image = input.contains("![");
    let mut image_depth = 0usize;
    let mut raw_image_text_indices = Vec::new();
    let mut raw: Option<(String, String)> = None;
    let unresolved = std::cell::RefCell::new(Vec::new());
    let dropped = std::cell::RefCell::new(Vec::new());
    let mut parser = djot_events(input, Some(&unresolved), Some(&dropped)).peekable();
    let comment_ends = djot_space::comment_ends(input, sink.djot_space.is_some());
    while let Some(mut event) = next_djot_event(
        &mut sink.djot_notes,
        &mut parser,
        input,
        sink.djot_space.as_deref(),
        &comment_ends,
    ) {
        correct_djot_email(&mut event);
        if let Some((format, text)) = raw.as_mut() {
            match event {
                Event::Str(s) => text.push_str(&s.replace("\r\n", "\n")),
                Event::End(Container::RawBlock { .. }) => {
                    let html = placeholder(sink, format, text);
                    events.push(Event::Start(
                        Container::RawBlock {
                            format: "html".into(),
                        },
                        Attributes::new(),
                    ));
                    events.push(Event::Str(format!("{html}\n").into()));
                    events.push(Event::End(Container::RawBlock {
                        format: "html".into(),
                    }));
                    raw = None;
                }
                Event::End(Container::RawInline { .. }) => {
                    push_djot_raw_inline(
                        &mut events,
                        format,
                        text,
                        image_depth > 0,
                        &mut raw_image_text_indices,
                    );
                    raw = None;
                }
                _ => {}
            }
            continue;
        }
        match event {
            Event::Start(Container::RawBlock { format } | Container::RawInline { format }, _) => {
                raw = Some((format.to_string(), String::new()));
            }
            Event::Start(c @ Container::Section { .. }, attrs) => {
                section = Some((c, attrs));
                wrapped.push(false);
            }
            Event::End(c @ Container::Section { .. }) => {
                if wrapped.pop() == Some(true) {
                    events.push(Event::End(c));
                }
            }
            // A heading outside a section carries the id jotdown generated; only an authored id is written.
            // carve#7053: a note heading keeps the Djot id, which Carve would number after the body's.
            Event::Start(Container::Heading { level, id, .. }, mut attrs) => {
                let (carrier, bare) =
                    heading_section(&mut events, section.take(), &mut wrapped, &mut attrs);
                has_section_carrier |= carrier;
                bare_heading = bare;
                let c = Container::Heading {
                    level,
                    has_section: note_depth == 0,
                    id,
                };
                events.push(Event::Start(c, attrs));
            }
            Event::Start(c @ Container::List { kind, tight }, mut attrs) => {
                mark_djot_list(kind, tight, &mut attrs);
                events.push(Event::Start(c, attrs));
            }
            end @ Event::End(Container::Heading { .. }) => {
                has_section_carrier |=
                    wrap_empty_heading(&mut events, bare_heading.take(), &mut wrapped);
                events.push(end);
            }
            other @ Event::Start(Container::Image(..), _) => {
                image_depth += 1;
                events.push(other);
            }
            other @ Event::End(Container::Image(..)) => {
                image_depth = image_depth.saturating_sub(1);
                events.push(other);
            }
            other => {
                note_depth = djot_note_depth(&other, note_depth);
                events.push(other);
            }
        }
    }
    drop(parser);
    let mut dropped = dropped.take();
    dropped.append(&mut sink.djot_notes.dropped_groups);
    dropped.sort_unstable();
    dropped.dedup();
    sink.djot_notes.dropped_groups = dropped;
    sink.djot_unresolved_losses = unresolved
        .borrow()
        .iter()
        .map(|&image| djot_unresolved::loss(image))
        .collect();
    record_djot_whitespace_losses(input, &events, &raw_image_text_indices, sink);
    events = mark_trailing_breaks(events, input, sink);
    sink.djot_heading_refs = djot_heading_refs::mark(&mut events, input);
    sink.djot_note_attrs = djot_note_attrs::capture(input, &events);
    encode_djot_destinations(&mut events);
    let marker = crate::jotdown::html::nested_link_marker(input);
    let html = render_djot_events(events, sink, has_section_carrier, has_image, &marker);
    sink.djot_nested_links = html.contains(&format!(" {marker}=")).then_some(marker);
    html
}

/// Opens the pending section of a heading: whether it is written, and if not, where the heading starts.
fn heading_section<'s>(
    events: &mut Vec<crate::jotdown::Event<'s>>,
    section: Option<(
        crate::jotdown::Container<'s>,
        crate::jotdown::Attributes<'s>,
    )>,
    wrapped: &mut [bool],
    heading: &mut crate::jotdown::Attributes<'s>,
) -> (bool, Option<(usize, crate::jotdown::Container<'s>)>) {
    let Some(open) = section else {
        return (false, None);
    };
    let container = open.0.clone();
    if open_section(events, open, wrapped, heading) {
        (true, None)
    } else {
        (false, Some((events.len(), container)))
    }
}

/// djot.js keeps the section of an empty heading, which the import then reports.
fn wrap_empty_heading<'s>(
    events: &mut Vec<crate::jotdown::Event<'s>>,
    bare: Option<(usize, crate::jotdown::Container<'s>)>,
    wrapped: &mut [bool],
) -> bool {
    use crate::jotdown::{Attributes, Event};
    let Some((at, container)) = bare else {
        return false;
    };
    if !events
        .iter()
        .skip(at + 1)
        .all(|e| matches!(e, Event::Attributes(..) | Event::Escape))
    {
        return false;
    }
    // The section exists to carry the empty heading through the HTML bridge.
    // Its parser-generated id is not an authored heading attribute.
    let container = match container {
        crate::jotdown::Container::Section { .. } => {
            crate::jotdown::Container::Section { id: "".into() }
        }
        other => other,
    };
    events.insert(at, Event::Start(container, Attributes::new()));
    if let Some(w) = wrapped.last_mut() {
        *w = true;
    }
    true
}

fn record_djot_whitespace_losses(
    input: &str,
    events: &[crate::jotdown::Event<'_>],
    raw_image_text_indices: &[usize],
    sink: &mut Sink,
) {
    if !djot_whitespace_loss::may_lose(input) {
        return;
    }
    let cr_input = input.contains('\r');
    let (internal_blank, terminal_blank) = if cr_input {
        cr_blank_lines(input)
    } else {
        (false, false)
    };
    let mut losses =
        djot_whitespace_loss::report(events, raw_image_text_indices, cr_input, terminal_blank);
    if cr_input {
        losses = reconcile_cr_losses(input, events, losses, internal_blank, terminal_blank);
    }
    if cr_input {
        let elided = djot_whitespace_loss::elided_attribute_breaks(input);
        losses = merge_elided_losses(losses, elided);
    }
    sink.djot_whitespace_losses = losses;
}

fn merge_elided_losses(
    losses: Vec<crate::api::Entry>,
    elided: Vec<(usize, crate::api::Entry)>,
) -> Vec<crate::api::Entry> {
    let mut result = Vec::with_capacity(losses.len() + elided.len());
    let mut events = losses.into_iter();
    let mut copied = 0usize;
    for (position, entry) in elided {
        while copied < position {
            let Some(event) = events.next() else {
                break;
            };
            result.push(event);
            copied += 1;
        }
        result.push(entry);
    }
    result.extend(events);
    result
}

fn reconcile_cr_losses(
    input: &str,
    events: &[crate::jotdown::Event<'_>],
    mut losses: Vec<crate::api::Entry>,
    internal_blank: bool,
    terminal_blank: bool,
) -> Vec<crate::api::Entry> {
    // Jotdown keeps some CR in text and elides attribute metadata.
    // Compare both event walks for reporting without changing the import.
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let normalized_events: Vec<_> = djot_events(&normalized, None, None)
        .map(|(event, _)| event)
        .collect();
    let normalized_losses = djot_whitespace_loss::report(&normalized_events, &[], false, false);
    if cr_block_trailing(input, events, &losses, &normalized_losses) {
        if losses.is_empty() {
            losses = normalized_losses;
        }
        if let Some(first) = losses.first_mut() {
            first.message = "Djot trailing soft break removed".into();
        }
        return losses;
    }
    if terminal_blank
        && input.contains("\r\n")
        && losses.is_empty()
        && normalized_losses.is_empty()
        && last_djot_block_is_wrapped(events)
        && djot_whitespace_loss::single_content_before_trailing_attributes(input)
    {
        return vec![djot_whitespace_loss::terminal_wrapped_loss(input)];
    }
    if prefer_normalized_cr_losses(
        input,
        events,
        &losses,
        &normalized_losses,
        internal_blank,
        terminal_blank,
    ) {
        let mut leading: Vec<_> = losses
            .into_iter()
            .take_while(|entry| entry.message == "Djot leading soft break removed")
            .collect();
        if !leading.is_empty()
            && !normalized_losses.is_empty()
            && !normalized_losses
                .iter()
                .any(|entry| entry.message == "Djot leading soft break removed")
        {
            leading.extend(normalized_losses);
            return leading;
        }
        return normalized_losses;
    }
    losses
}

fn cr_block_trailing(
    input: &str,
    events: &[crate::jotdown::Event<'_>],
    losses: &[crate::api::Entry],
    normalized: &[crate::api::Entry],
) -> bool {
    let extra = |entries: &[crate::api::Entry]| {
        entries.len() == 1
            && entries
                .first()
                .is_some_and(|entry| entry.message == "Djot extra soft break removed")
    };
    input.contains("\r\n")
        && last_djot_block_is_wrapped(events)
        && djot_whitespace_loss::trailing_attribute_line(input)
        && djot_whitespace_loss::single_content_before_trailing_attributes(input)
        && (extra(losses) || extra(normalized))
}

fn last_djot_block_is_wrapped(events: &[crate::jotdown::Event<'_>]) -> bool {
    use crate::jotdown::{Container, Event};
    let mut wrappers = 0usize;
    let mut last = false;
    for event in events {
        match event {
            Event::Start(Container::Blockquote | Container::List { .. }, _) => wrappers += 1,
            Event::End(Container::Blockquote | Container::List { .. }) => {
                wrappers = wrappers.saturating_sub(1);
            }
            Event::Start(Container::Heading { .. }, _) => last = true,
            Event::Start(Container::Paragraph, _) => last = wrappers > 0,
            _ => {}
        }
    }
    last
}

fn prefer_normalized_cr_losses(
    input: &str,
    events: &[crate::jotdown::Event<'_>],
    losses: &[crate::api::Entry],
    normalized: &[crate::api::Entry],
    internal_blank: bool,
    terminal_blank: bool,
) -> bool {
    let mixed_terminal_blank = terminal_blank
        && input.contains('\n')
        && normalized.is_empty()
        && losses
            .iter()
            .all(|entry| entry.message == "Djot trailing soft break removed");
    let normalized_extra = normalized
        .iter()
        .any(|entry| entry.message == "Djot extra soft break removed");
    let original_extra = losses
        .iter()
        .any(|entry| entry.message == "Djot extra soft break removed");
    internal_blank
        || mixed_terminal_blank
        || normalized.len() > losses.len()
        || (input.contains('\n')
            && !last_djot_block_is_wrapped(events)
            && normalized.len() == losses.len()
            && normalized_extra
            && !original_extra)
        || (terminal_blank
            && normalized.len() == losses.len()
            && normalized_extra
            && !original_extra)
}

fn cr_blank_lines(input: &str) -> (bool, bool) {
    let bytes = input.as_bytes();
    let mut internal = false;
    let mut terminal = false;
    for (at, byte) in bytes.iter().enumerate() {
        if *byte != b'\r' {
            continue;
        }
        let mut next = at + 1;
        while matches!(bytes.get(next), Some(b' ' | b'\t')) {
            next += 1;
        }
        if bytes.get(next) == Some(&b'\r') {
            internal |= next + 1 < bytes.len();
            terminal |= next + 1 == bytes.len();
        }
    }
    (internal, terminal)
}

fn mark_djot_list(
    kind: crate::jotdown::ListKind,
    tight: bool,
    attrs: &mut crate::jotdown::Attributes<'_>,
) {
    use crate::jotdown::{Attributes, ListKind, OrderedListStyle};
    if tight {
        attrs.extend(Attributes::try_from(r#"{data-carve-tight=""}"#).unwrap_or_default());
    }
    if let ListKind::Ordered { start, style, .. } = kind {
        if start == 0 {
            attrs.extend(Attributes::try_from("{start=0}").unwrap_or_default());
        }
        if matches!(style, OrderedListStyle::Paren) {
            attrs.extend(Attributes::try_from(r#"{data-delim=")"}"#).unwrap_or_default());
        }
    }
}

/// Correct jotdown's email-shaped autolinks with an explicit URI scheme at the HTML bridge.
fn correct_djot_email(event: &mut crate::jotdown::Event<'_>) {
    use crate::jotdown::{Attributes, Container, Event, LinkType};
    let (destination, kind, attrs) = match event {
        Event::Start(Container::Link(destination, kind), attrs) => (destination, kind, Some(attrs)),
        Event::End(Container::Link(destination, kind)) => (destination, kind, None),
        _ => return,
    };
    if *kind != LinkType::Email || !djot_has_scheme(destination) {
        return;
    }
    *kind = LinkType::AutoLink;
    if let Some(attrs) = attrs {
        let angled = format!("<{destination}>");
        if destination
            .split_once(':')
            .is_some_and(|(scheme, _)| scheme.len() >= 2)
            && matches!(crate::inline::angle(&angled, 0), Some(crate::inline::Angle::Autolink { end, .. }) if end == angled.len())
        {
            attrs.extend(Attributes::try_from(r#"{data-carve-autolink=""}"#).unwrap_or_default());
        }
    }
}

fn djot_has_scheme(text: &str) -> bool {
    let Some((scheme, _)) = text.split_once(':') else {
        return false;
    };
    let mut bytes = scheme.bytes();
    bytes.next().is_some_and(|c| c.is_ascii_alphabetic())
        && bytes.all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'.' | b'-'))
}

/// Match carve-js#5875: Djot destinations are encoded before its HTML bridge renders them.
fn encode_djot_destinations(events: &mut [crate::jotdown::Event<'_>]) {
    use crate::jotdown::{Container, Event, LinkType, SpanLinkType};
    for event in events {
        match event {
            Event::Start(Container::Link(dst, kind), _)
            | Event::End(Container::Link(dst, kind))
                if !matches!(
                    kind,
                    LinkType::Email | LinkType::Span(SpanLinkType::Unresolved)
                ) =>
            {
                encode_djot_destination(dst);
            }
            Event::Start(Container::Image(dst, kind), _)
            | Event::End(Container::Image(dst, kind))
                if *kind != SpanLinkType::Unresolved =>
            {
                encode_djot_destination(dst);
            }
            _ => {}
        }
    }
}

/// JavaScript's `\s` plus the quote, angle marks and backtick of the 0.1 Djot importer.
fn djot_destination_unspellable(ch: char) -> bool {
    matches!(
        ch,
        '\u{0009}'..='\u{000D}'
            | ' '
            | '"'
            | '<'
            | '>'
            | '`'
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
            | '\u{FEFF}'
    )
}

fn encode_djot_destination(destination: &mut std::borrow::Cow<'_, str>) {
    use std::fmt::Write as _;
    if !destination.chars().any(djot_destination_unspellable) {
        return;
    }
    let mut encoded = String::with_capacity(destination.len());
    for ch in destination.chars() {
        if djot_destination_unspellable(ch) {
            let mut utf8 = [0; 4];
            for byte in ch.encode_utf8(&mut utf8).bytes() {
                let _ = write!(encoded, "%{byte:02X}");
            }
        } else {
            encoded.push(ch);
        }
    }
    *destination = std::borrow::Cow::Owned(encoded);
}

/// The note nesting after `event`.
fn djot_note_depth(event: &crate::jotdown::Event<'_>, depth: usize) -> usize {
    use crate::jotdown::{Container, Event};
    match event {
        Event::Start(Container::Footnote { .. }, _) => depth + 1,
        Event::End(Container::Footnote { .. }) => depth.saturating_sub(1),
        _ => depth,
    }
}

/// A single final definition already occupies the renderer's terminal note position.
fn single_terminal_djot_note(input: &str) -> bool {
    let body = input.strip_suffix('\n').unwrap_or(input);
    let body = body.strip_suffix('\r').unwrap_or(body);
    let start = body.rfind('\n').map_or(0, |at| at + 1);
    let line = &body[start..];
    let before = &input[..start.saturating_sub(1)];
    let before = before.strip_suffix('\r').unwrap_or(before);
    starts_note_definition(line) && !line.contains('\r') && !has_note_definition(before)
}

fn starts_note_definition(text: &str) -> bool {
    text.strip_prefix("[^").is_some_and(|label| {
        label
            .find([']', '\r', '\n'])
            .is_some_and(|end| end > 0 && label[end..].starts_with("]:"))
    })
}

/// Whether `[^label]:` occurs anywhere, in one pass over the bracket-free runs.
fn has_note_definition(text: &str) -> bool {
    text.split(['\r', '\n']).any(|line| {
        let mut runs = line.split(']').peekable();
        while let Some(run) = runs.next() {
            if runs.peek().is_some_and(|next| next.starts_with(':'))
                && run.find("[^").is_some_and(|at| at + 2 < run.len())
            {
                return true;
            }
        }
        false
    })
}

/// A final backslash breaks the line in djot.js even without a newline after it.
fn djot_terminated(input: &str) -> std::borrow::Cow<'_, str> {
    if !input.ends_with('\n') && input.trim_end_matches([' ', '\t']).ends_with('\\') {
        format!("{input}\n").into()
    } else {
        input.into()
    }
}

/// djot.js keeps a block-final hard break, which the HTML reading trims at a block edge; a raw
/// comment the input does not spell keeps it until `drop_break_marks` removes the comment.
fn mark_trailing_breaks<'s>(
    events: Vec<crate::jotdown::Event<'s>>,
    input: &str,
    sink: &mut Sink,
) -> Vec<crate::jotdown::Event<'s>> {
    use crate::jotdown::{Attributes, Container, Event};
    if !input.contains('\\') {
        return events;
    }
    let ends_block = |at: usize| {
        for event in events.iter().skip(at + 1) {
            match event {
                Event::End(Container::Paragraph | Container::Heading { .. }) => return true,
                Event::End(c) if !c.is_block() => {}
                _ => return false,
            }
        }
        false
    };
    let targets: Vec<usize> = events
        .iter()
        .enumerate()
        .filter(|&(at, event)| matches!(event, Event::Hardbreak) && ends_block(at))
        .map(|(at, _)| at)
        .collect();
    if targets.is_empty() {
        return events;
    }
    let mut mark = String::from("<!--carve-hub-break-->");
    for index in 0.. {
        if !input.contains(&mark) {
            break;
        }
        mark = format!("<!--carve-hub-break-{index}-->");
    }
    let span = format!(r#"<span data-carve-raw="html">{}</span>"#, escape(&mark));
    let raw = || Container::RawInline {
        format: "html".into(),
    };
    let mut marked = Vec::with_capacity(events.len() + 3 * targets.len());
    let mut next = targets.iter().peekable();
    for (at, event) in events.into_iter().enumerate() {
        marked.push(event);
        if next.next_if(|&&target| target == at).is_some() {
            marked.push(Event::Start(raw(), Attributes::new()));
            marked.push(Event::Str(span.clone().into()));
            marked.push(Event::End(raw()));
        }
    }
    sink.djot_break = Some(mark);
    marked
}

fn render_djot_events(
    events: Vec<crate::jotdown::Event<'_>>,
    sink: &mut Sink,
    has_section_carrier: bool,
    has_image: bool,
    marker: &str,
) -> String {
    if sink.djot_placed {
        if has_section_carrier {
            use crate::jotdown::{Container, Event};
            let sections = events.iter().filter(|event| {
                !matches!(
                    event,
                    Event::Start(Container::Section { .. }, _)
                        | Event::End(Container::Section { .. })
                )
            });
            if has_image {
                record_djot_note_positions_with_images(sections, sink);
            } else {
                record_djot_note_positions(sections, sink);
            }
        } else if has_image {
            record_djot_note_positions_with_images(events.iter(), sink);
        } else {
            record_djot_note_positions(events.iter(), sink);
        }
    }
    let events = if sink.djot_positions.is_empty() {
        events
    } else {
        djot_note_slots::mark(events, &sink.marker)
    };
    let (html, note_like) =
        crate::jotdown::html::render_to_string_for_import(events.into_iter(), marker);
    sink.djot_note_like = note_like;
    html
}

/// References in alt text call no note (see the jotdown renderer).
#[derive(Default)]
struct DjotImageState {
    depth: usize,
}

impl DjotImageState {
    fn keep(&mut self, event: &crate::jotdown::Event<'_>) -> bool {
        use crate::jotdown::{Container, Event};
        match event {
            Event::Start(Container::Image(..), _) => self.depth += 1,
            Event::End(Container::Image(..)) => self.depth = self.depth.saturating_sub(1),
            Event::FootnoteReference(..) => return self.depth == 0,
            _ => {}
        }
        true
    }
}

fn record_djot_note_positions_with_images<'e, 's>(
    events: impl Iterator<Item = &'e crate::jotdown::Event<'s>>,
    sink: &mut Sink,
) where
    's: 'e,
{
    let mut image = DjotImageState::default();
    record_djot_note_positions(events.filter(|event| image.keep(event)), sink);
}

/// The HTML renderer emits notes in reference order, so retain only their
/// authored position among blocks and the renderer's reference numbering.
fn record_djot_note_positions<'e, 's>(
    events: impl Iterator<Item = &'e crate::jotdown::Event<'s>>,
    sink: &mut Sink,
) where
    's: 'e,
{
    use crate::jotdown::{Container, Event};
    let mut flow_depth = 0usize;
    let mut blocks = 0usize;
    let mut note_stack = Vec::new();
    let mut main_refs = Vec::new();
    let mut note_refs: HashMap<String, Vec<String>> = HashMap::new();
    for event in events {
        match event {
            Event::Start(Container::Footnote { label }, _) => {
                let label = crate::chars::fold_label(label);
                sink.djot_positions.push((label.clone(), blocks));
                // A later definition replaces the earlier body and its references.
                note_refs.insert(label.clone(), Vec::new());
                note_stack.push(label);
            }
            Event::End(Container::Footnote { .. }) => {
                note_stack.pop();
            }
            Event::Start(Container::Document, _) | Event::End(Container::Document) => {}
            Event::Start(Container::LinkDefinition { .. }, _) => {
                flow_depth += 1;
            }
            Event::Start(_, _) => {
                if flow_depth == 0 && note_stack.is_empty() {
                    blocks += 1;
                }
                flow_depth += 1;
            }
            Event::End(_) => {
                flow_depth = flow_depth.saturating_sub(1);
            }
            Event::ThematicBreak(_) => {
                record_djot_break(&mut blocks, flow_depth, &note_stack);
            }
            Event::FootnoteReference(label, _) => {
                let label = crate::chars::fold_label(label);
                if let Some(note) = note_stack.last() {
                    note_refs.entry(note.clone()).or_default().push(label);
                } else {
                    main_refs.push(label);
                }
            }
            _ => {}
        }
    }
    let defined = defined_djot_labels(&sink.djot_positions);
    number_djot_refs(main_refs, note_refs, &defined, &mut sink.djot_numbers);
}

/// Each definition label once, in the order of its first definition.
fn defined_djot_labels(positions: &[(String, usize)]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    positions
        .iter()
        .filter(|(label, _)| seen.insert(label.as_str()))
        .map(|(label, _)| label.clone())
        .collect()
}

fn record_djot_break(blocks: &mut usize, flow_depth: usize, note_stack: &[String]) {
    if flow_depth == 0 && note_stack.is_empty() {
        *blocks += 1;
    }
}

/// Mirrors the renderer: references in reading order, then each unreferenced definition in
/// definition order, each followed by the references its note body reaches.
fn number_djot_refs(
    mut main_refs: Vec<String>,
    mut note_refs: HashMap<String, Vec<String>>,
    defined: &[String],
    numbers: &mut HashMap<String, usize>,
) {
    let mut at = 0;
    let mut unreferenced = defined.iter();
    loop {
        if at == main_refs.len() {
            match unreferenced.find(|label| !numbers.contains_key(*label)) {
                Some(label) => main_refs.push(label.clone()),
                None => break,
            }
        }
        let Some(label) = main_refs.get(at).cloned() else {
            break;
        };
        at += 1;
        if numbers.contains_key(&label) {
            continue;
        }
        numbers.insert(label.clone(), numbers.len() + 1);
        if let Some(more) = note_refs.remove(&label) {
            main_refs.extend(more);
        }
    }
}

/// C2-M-026, C2-M-027: djot.js gives an authored id and every other attribute to the section, so the
/// importer drops and reports the rest; without an id they stay on the heading.
fn open_section<'s>(
    events: &mut Vec<crate::jotdown::Event<'s>>,
    (section, more): (
        crate::jotdown::Container<'s>,
        crate::jotdown::Attributes<'s>,
    ),
    wrapped: &mut [bool],
    heading: &mut crate::jotdown::Attributes<'s>,
) -> bool {
    if more.contains_key("id") && more.unique_pairs().any(|(key, _)| key != "id") {
        events.push(crate::jotdown::Event::Start(section, more));
        if let Some(w) = wrapped.last_mut() {
            *w = true;
        }
        true
    } else {
        heading.extend(more);
        false
    }
}

/// The finished GFM tree of the unused-note document; its own notes are all called, the
/// first `notes` of them by its first line. The losses in those go to `losses`.
pub(super) fn import_notes(
    synthetic: &str,
    notes: usize,
    reading: Reading,
    losses: &mut Vec<super::Entry>,
) -> Option<Value> {
    let mut sink = Sink::with_math(reading.math);
    sink.dialect = reading.dialect;
    let html = to_html(synthetic, ImportFormat::Gfm, &mut sink).ok()?;
    let mut parsed = crate::import::parse_html(&html).ok()?;
    if sink.dialect.attributes {
        dialect::attach::attach(parsed.dom_mut(), &mut sink.attribute_cache);
    }
    let imported = crate::import::build(
        &html,
        parsed,
        true,
        false,
        false,
        crate::import::Edges::Markdown,
        None,
    )
    .ok()?;
    let mut items = html.match_indices("<li id=\"fn-").map(|(at, _)| at);
    let start = items.next().unwrap_or(html.len());
    let end = items.nth(notes.saturating_sub(1)).unwrap_or(html.len());
    losses.extend(imported.diagnostics.into_iter().filter(|entry| {
        entry
            .range
            .as_ref()
            .is_some_and(|range| (start..end).contains(&range.start_offset))
    }));
    sink.references.notes.clear();
    Some(finish(imported.tree, &sink, losses))
}

/// The tree of the HTML importer with the frontmatter in front and each raw
/// placeholder swapped back for the block it stands for. The losses in the notes it
/// restores go to `losses`.
pub(crate) fn finish(mut tree: Value, sink: &Sink, losses: &mut Vec<super::Entry>) -> Value {
    if let Some(children) = tree.get_mut("children").and_then(Value::as_array_mut) {
        if !sink.raw.is_empty() {
            restore(children, sink);
        }
        if sink.dialect.carries() {
            dialect::attach::restore_tree(children);
        }
        if !sink.carrier_admonitions.is_empty() {
            admonition_carriers::restore_fields(children, sink);
        }
        if !sink.carrier_list_attrs.is_empty() {
            definition_carriers::restore_attrs(children, sink);
        }
        if sink.gfm {
            attach_list_comments(children);
        }
        super::gfm::restore(children, &sink.references, sink.reading(), losses);
        if sink.math == Math::On {
            math_code::separate(children);
        }
        abbreviations::restore(children, &sink.abbreviations, &sink.references);
        fill_empty_items(children);
        if let Some(mark) = &sink.djot_break {
            drop_break_marks(children, mark);
        }
        if sink.is_djot {
            restore_djot_notes(children, sink);
        } else if sink.gfm {
            // The evidence restores a note after the HTML import filled the empty ones (carve-rs#5341).
            crate::import::fill_empty_notes(children);
        }
        if let Some(marker) = &sink.djot_space {
            djot_space::restore(children, marker, true);
        }
        if let Some((format, value)) = &sink.frontmatter {
            children.insert(
                0,
                obj! {"type" => "frontmatter", "format" => format, "value" => value},
            );
        }
    }
    if let Some(notes) = &sink.djot_note_attrs {
        notes.restore(&mut tree);
    }
    if let Some(refs) = &sink.djot_heading_refs {
        djot_heading_refs::restore(&mut tree, refs);
    }
    tree
}

/// A GFM abbreviation definition changes the reading of plain text in its
/// imported Carve source. Use the parser's whole-word matcher before writing.
pub(crate) fn resolve_abbreviations(tree: &mut Value) {
    let Some(children) = tree.get_mut("children").and_then(Value::as_array_mut) else {
        return;
    };
    let mut definitions = std::collections::BTreeMap::new();
    for child in children.iter() {
        if child.get("type").and_then(Value::as_str) == Some("abbreviation_def")
            && let (Some(key), Some(expansion)) = (
                child.get("key").and_then(Value::as_str),
                child.get("expansion").and_then(Value::as_str),
            )
        {
            definitions
                .entry(key.to_string())
                .or_insert_with(|| expansion.to_string());
        }
    }
    if definitions.is_empty() {
        return;
    }
    let definitions: Vec<(String, String)> = definitions.into_iter().collect();
    resolve_abbreviation_children(children, &definitions, None, None, false);
}

fn resolve_abbreviation_children(
    nodes: &mut Vec<Value>,
    definitions: &[(String, String)],
    before: Option<char>,
    after: Option<char>,
    inline_flow: bool,
) {
    let (befores, afters) = flow_contexts(nodes, before, after, inline_flow);
    let mut output = Vec::with_capacity(nodes.len());
    for (index, mut node) in nodes.drain(..).enumerate() {
        let before = befores.get(index).copied().flatten();
        let after = afters.get(index).copied().flatten();
        if node.get("type").and_then(Value::as_str) == Some("text") {
            let text = node.get("value").and_then(Value::as_str).unwrap_or("");
            let hits = crate::inline::abbreviation_hits(text, before, after, definitions);
            if hits.is_empty() {
                output.push(node);
                continue;
            }
            let mut from = 0;
            for (start, end, term_index) in hits {
                if start > from {
                    output.push(
                        obj! {"type" => "text", "value" => text.get(from..start).unwrap_or("")},
                    );
                }
                let Some((key, expansion)) = definitions.get(term_index) else {
                    continue;
                };
                output.push(obj! {"type" => "abbreviation", "key" => key, "expansion" => expansion, "namespace" => "abbr"});
                from = end;
            }
            if from < text.len() {
                output.push(obj! {"type" => "text", "value" => text.get(from..).unwrap_or("")});
            }
        } else {
            if node.get("type").and_then(Value::as_str) == Some("abbreviation")
                && (before.is_some_and(crate::chars::is_word)
                    || after.is_some_and(crate::chars::is_word))
            {
                unspellable_abbreviation_as_span(&mut node);
            }
            let inline = inline_container(node.get("type").and_then(Value::as_str).unwrap_or(""));
            if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
                resolve_abbreviation_children(children, definitions, before, after, inline);
            }
            output.push(node);
        }
    }
    *nodes = output;
}

fn unspellable_abbreviation_as_span(node: &mut Value) {
    let Some(m) = node.as_object_mut() else {
        return;
    };
    let (Some(key), Some(expansion)) = (
        m.get("key").and_then(Value::as_str).map(str::to_string),
        m.get("expansion")
            .and_then(Value::as_str)
            .map(str::to_string),
    ) else {
        return;
    };
    m.insert("type".into(), "span".into());
    m.remove("key");
    m.remove("expansion");
    m.remove("namespace");
    m.insert(
        "children".into(),
        arr![obj! {"type" => "text", "value" => key}],
    );
    let attrs = m
        .entry_or_insert_with("attrs".into(), || {
            Value::Object(crate::import::value::Map::new())
        })
        .and_then(Value::as_object_mut);
    if let Some(attrs) = attrs {
        let key_values = attrs
            .entry_or_insert_with("keyValues".into(), || arr![])
            .and_then(Value::as_array_mut);
        if let Some(key_values) = key_values {
            key_values.insert(0, arr!["abbr", expansion]);
        }
    }
}

fn inline_container(kind: &str) -> bool {
    matches!(
        kind,
        "paragraph"
            | "cell_paragraph"
            | "heading"
            | "caption"
            | "definition_term"
            | "line_block_line"
    ) || crate::reader::is_inline_container(kind)
}

fn flow_contexts(
    nodes: &[Value],
    before: Option<char>,
    after: Option<char>,
    inline: bool,
) -> (Vec<Option<char>>, Vec<Option<char>>) {
    let mut befores = vec![None; nodes.len()];
    let mut afters = vec![None; nodes.len()];
    if !inline {
        return (befores, afters);
    }
    let mut prev = before;
    for (slot, node) in befores.iter_mut().zip(nodes) {
        *slot = prev;
        prev = last_flow_char(node).or(prev);
    }
    let mut next = after;
    for (slot, node) in afters.iter_mut().rev().zip(nodes.iter().rev()) {
        *slot = next;
        next = first_flow_char(node).or(next);
    }
    (befores, afters)
}

fn first_flow_char(node: &Value) -> Option<char> {
    match node.get("type")?.as_str()? {
        "text" => node.get("value")?.as_str()?.chars().next(),
        "abbreviation" => node.get("key")?.as_str()?.chars().next(),
        "code" | "image" | "math" | "raw_inline" | "literal_inline" | "symbol" | "mention"
        | "tag" | "autolink" | "xref" | "footnote_ref" | "snippet_use" | "non_breaking_space"
        | "smart_punctuation" | "comment" | "soft_break" | "hard_break" => Some(' '),
        _ => node
            .get("children")?
            .as_array()?
            .iter()
            .find_map(first_flow_char),
    }
}

fn last_flow_char(node: &Value) -> Option<char> {
    match node.get("type")?.as_str()? {
        "text" => node.get("value")?.as_str()?.chars().next_back(),
        "abbreviation" => node.get("key")?.as_str()?.chars().next_back(),
        "code" | "image" | "math" | "raw_inline" | "literal_inline" | "symbol" | "mention"
        | "tag" | "autolink" | "xref" | "footnote_ref" | "snippet_use" | "non_breaking_space"
        | "smart_punctuation" | "comment" | "soft_break" | "hard_break" => Some(' '),
        _ => node
            .get("children")?
            .as_array()?
            .iter()
            .rev()
            .find_map(last_flow_char),
    }
}

fn drop_break_marks(nodes: &mut [Value], mark: &str) {
    for node in nodes {
        if matches!(
            node.get("type").and_then(Value::as_str),
            Some("paragraph" | "heading")
        ) {
            drop_last_break_mark(node, mark);
        } else if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
            drop_break_marks(children, mark);
        }
    }
}

fn drop_last_break_mark(block: &mut Value, mark: &str) {
    let mut children = block.get_mut("children").and_then(Value::as_array_mut);
    while let Some(nodes) = children {
        let len = nodes.len();
        let marked = len > 1
            && nodes.last().is_some_and(|last| {
                last.get("type").and_then(Value::as_str) == Some("raw_inline")
                    && last.get("value").and_then(Value::as_str) == Some(mark)
            })
            && nodes
                .get(len - 2)
                .and_then(|node| node.get("type"))
                .and_then(Value::as_str)
                == Some("hard_break");
        if marked {
            nodes.pop();
            return;
        }
        children = nodes
            .last_mut()
            .and_then(|last| last.get_mut("children"))
            .and_then(Value::as_array_mut);
    }
}

fn restore_djot_notes(children: &mut Vec<Value>, sink: &Sink) {
    if sink.djot_positions.is_empty() {
        comment_empty_djot_notes(children);
        return;
    }
    let authored = djot_note_slots::take(children, &sink.marker);
    let mut flow = Vec::new();
    let mut notes = Vec::new();
    for node in std::mem::take(children) {
        if node.get("type").and_then(Value::as_str) == Some("footnote") {
            notes.push(Some(node));
        } else {
            flow.push(node);
        }
    }
    let flow_len = flow.len();
    let mut slots: Vec<Vec<Value>> = vec![Vec::new(); flow_len + 1];
    let mut last = HashMap::new();
    for (index, (label, _)) in sink.djot_positions.iter().enumerate() {
        last.insert(label.as_str(), index);
    }
    for (index, (label, before)) in sink.djot_positions.iter().enumerate() {
        if last.get(label.as_str()) != Some(&index) {
            continue;
        }
        let Some(&ordinal) = sink.djot_numbers.get(label) else {
            continue;
        };
        // The HTML renderer may emit a nested, unreferenced definition before
        // its outer definition. Prefer its authored key over renderer order.
        let by_key = notes.iter().position(|candidate| {
            candidate
                .as_ref()
                .and_then(|note| note.get("key"))
                .and_then(Value::as_str)
                == Some(label.as_str())
        });
        if let Some(note) = notes
            .get_mut(by_key.unwrap_or_else(|| ordinal.saturating_sub(1)))
            .and_then(Option::take)
            && let Some(slot) = slots.get_mut(
                authored
                    .get(index)
                    .copied()
                    .flatten()
                    .unwrap_or(*before)
                    .min(flow_len),
            )
        {
            slot.push(note);
        }
    }
    let mut placed = Vec::with_capacity(flow_len + notes.len());
    for (slot, node) in slots.iter_mut().zip(flow) {
        placed.append(slot);
        placed.push(node);
    }
    placed.extend(notes.into_iter().flatten());
    if let Some(slot) = slots.last_mut() {
        placed.append(slot);
    }
    *children = placed;
    comment_empty_djot_notes(children);
}

fn comment_empty_djot_notes(children: &mut [Value]) {
    for node in children {
        if node.get("type").and_then(Value::as_str) == Some("footnote")
            && node
                .get("children")
                .and_then(Value::as_array)
                .is_some_and(Vec::is_empty)
        {
            node.set(
                "children",
                arr![obj! {"type" => "comment", "form" => "line", "value" => ""}],
            );
        }
    }
}

/// An empty source item or description is a marker plus a comment, as a
/// parse of `- %%` gives (C2-A-186); a childless one has no spelling (C2-W-057).
fn fill_empty_items(nodes: &mut [Value]) {
    for node in nodes {
        let is_item = matches!(
            node.get("type").and_then(Value::as_str),
            Some("list_item" | "definition_description")
        );
        let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) else {
            continue;
        };
        if is_item && children.is_empty() {
            children.push(obj! {"type" => "comment", "form" => "line", "value" => ""});
        } else {
            fill_empty_items(children);
        }
    }
}

fn raw_placeholder<'a>(node: &Value, sink: &'a Sink) -> Option<&'a (String, String)> {
    let value = node.get("value")?.as_str()?;
    let index = value
        .strip_prefix("<!--")?
        .strip_prefix(sink.marker.as_str())?
        .trim_end_matches('\n')
        .strip_suffix("-->")?
        .parse::<usize>()
        .ok()?;
    sink.raw.get(index)
}

/// The raw block or comment that an inline placeholder stands for.
fn inline_placeholder<'a>(node: &Value, sink: &'a Sink) -> Option<&'a (String, String)> {
    (node.get("type").and_then(Value::as_str) == Some("raw_inline"))
        .then(|| raw_placeholder(node, sink))
        .flatten()
}

fn is_break(node: &Value) -> bool {
    matches!(
        node.get("type").and_then(Value::as_str),
        Some("soft_break" | "hard_break")
    )
}

fn flush_raw_run(out: &mut Vec<Value>, paragraph: &Value, run: &mut Vec<Value>) {
    let leading = run.iter().take_while(|node| is_break(node)).count();
    let trailing = run.iter().rev().take_while(|node| is_break(node)).count();
    run.truncate(run.len().saturating_sub(trailing));
    run.drain(..leading.min(run.len()));
    if !run.is_empty() {
        let mut block = paragraph.clone();
        block.set("children", Value::Array(std::mem::take(run)));
        out.push(block);
    }
}

fn paragraph_inlines(node: &Value) -> Option<&Vec<Value>> {
    (node.get("type").and_then(Value::as_str) == Some("paragraph"))
        .then(|| node.get("children").and_then(Value::as_array))
        .flatten()
}

/// A tight item has no `<p>`, so a block that interrupts its paragraph reaches the tree
/// inside it. The placeholder splits the paragraph again; a GFM line comment below text stays.
fn split_raw_blocks(nodes: &mut Vec<Value>, sink: &Sink) {
    let holds_block = |node: &Value| {
        paragraph_inlines(node).is_some_and(|inlines| {
            inlines
                .iter()
                .any(|inline| inline_placeholder(inline, sink).is_some())
        })
    };
    if !nodes.iter().any(holds_block) {
        return;
    }
    let mut out = Vec::with_capacity(nodes.len());
    for node in std::mem::take(nodes) {
        match paragraph_inlines(&node).filter(|_| holds_block(&node)) {
            Some(inlines) => split_paragraph(&mut out, &node, inlines, sink),
            None => out.push(node),
        }
    }
    *nodes = out;
}

fn split_paragraph(out: &mut Vec<Value>, node: &Value, inlines: &[Value], sink: &Sink) {
    // Cloning the original paragraph for every segment would copy its inline list repeatedly.
    let mut base = node.clone();
    base.set("children", Value::Array(Vec::new()));
    let mut run = Vec::new();
    for (at, inline) in inlines.iter().enumerate() {
        let Some(kept) = inline_placeholder(inline, sink) else {
            run.push(inline.clone());
            continue;
        };
        if is_line_comment(kept, sink) && !run.iter().all(is_break) {
            run.push(inline.clone());
            // A line comment runs to the end of its line.
            if inlines.get(at + 1).is_some_and(|next| !is_break(next)) {
                run.push(obj! {"type" => "soft_break"});
            }
            continue;
        }
        flush_raw_run(out, &base, &mut run);
        let marker = inline
            .get("value")
            .and_then(Value::as_str)
            .unwrap_or_default();
        out.push(
            obj! {"type" => "raw_block", "format" => "html", "value" => format!("{marker}\n")},
        );
    }
    flush_raw_run(out, &base, &mut run);
}

fn kept_comment((format, value): &(String, String), sink: &Sink) -> Option<Value> {
    (sink.gfm && format == "html")
        .then(|| gfm_comment(value))
        .flatten()
}

fn is_line_comment(kept: &(String, String), sink: &Sink) -> bool {
    kept_comment(kept, sink)
        .is_some_and(|comment| comment.get("form").and_then(Value::as_str) == Some("line"))
}

fn restore(nodes: &mut Vec<Value>, sink: &Sink) {
    split_raw_blocks(nodes, sink);
    for node in nodes {
        let block = node.get("type").and_then(Value::as_str) == Some("raw_block");
        let kept = if block {
            raw_placeholder(node, sink)
        } else {
            inline_placeholder(node, sink)
        };
        if let Some(kept) = kept {
            restore_raw(node, block, kept, sink);
            continue;
        }
        if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
            restore(children, sink);
        }
    }
}

fn restore_raw(node: &mut Value, block: bool, kept: &(String, String), sink: &Sink) {
    if let Some(comment) = kept_comment(kept, sink) {
        *node = comment;
        return;
    }
    let (format, value) = kept;
    let value = if !block {
        value.strip_suffix('\n').unwrap_or(value).to_string()
    } else if value.ends_with('\n') {
        value.clone()
    } else {
        format!("{value}\n")
    };
    node.set("format", format.as_str());
    node.set("value", value);
}

fn gfm_comment(value: &str) -> Option<Value> {
    let inner = value.trim().strip_prefix("<!--")?.strip_suffix("-->")?;
    if inner.contains("<!--") || inner.contains("-->") {
        return None;
    }
    let form = if inner.contains('\n') {
        "block"
    } else {
        "line"
    };
    Some(obj! {"type" => "comment", "form" => form, "value" => inner.trim()})
}

/// The children of the last item of `list`. With `nested`, those of the innermost last item,
/// which reads a line comment below it (C2-B-138).
fn comment_item(list: &mut Value, nested: bool) -> Option<&mut Vec<Value>> {
    let mut children = last_item(list)?;
    while nested && children.last().is_some_and(is_filled_list) {
        children = last_item(children.last_mut()?)?;
    }
    Some(children)
}

fn last_item(list: &mut Value) -> Option<&mut Vec<Value>> {
    let items = list.get_mut("children")?.as_array_mut()?;
    items.last_mut()?.get_mut("children")?.as_array_mut()
}

fn is_filled_list(node: &Value) -> bool {
    node.get("type").and_then(Value::as_str) == Some("list")
        && node
            .get("children")
            .and_then(Value::as_array)
            .is_some_and(|items| !items.is_empty())
}

fn attach_list_comments(nodes: &mut Vec<Value>) {
    for node in nodes.iter_mut() {
        if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
            attach_list_comments(children);
        }
    }
    let mut at = 1;
    while at < nodes.len() {
        let follows_list = nodes.get(at - 1).is_some_and(is_filled_list)
            && nodes
                .get(at)
                .and_then(|node| node.get("type"))
                .and_then(Value::as_str)
                == Some("comment");
        if follows_list {
            let comment = nodes.remove(at);
            let nested = comment.get("form").and_then(Value::as_str) == Some("line");
            if let Some(children) = nodes
                .get_mut(at - 1)
                .and_then(|list| comment_item(list, nested))
            {
                children.push(comment);
            }
        } else {
            at += 1;
        }
    }
}
