//! Markdown and GFM to HTML through comrak, with the source recovery and node
//! rewrites the import needs.

use super::super::{Error, ImportFormat, ImportInputReason};
use super::{
    Destinations, Math, Sink, abbreviations, alert, alert_eligible, assess, caret_images,
    control_url, definition_items, dialect, dotless_labels, drop_repeated_notes, enclosing, escape,
    flatten_nested_links, gfm_directives, keep_image_notes, label_fold, lazy_html, lf_endings,
    list_cap, mapped_shields, mark_tight, markdown_body_options, node_id, note_definition_labels,
    orphan_thematic, placeholder, read_document, recovery, reference_tasks, rewrite_math,
    scope_task, semantic_tags, source_masks, split_frontmatter, tabbed_break, text_emails,
    title_positions, www_hosts,
};

/// `CommonMark` has no notes, so only a definition, an autolink or an empty title
/// changes what the reference scan restores there.
pub(super) fn wants_reference_scan(read: &str, gfm: bool) -> bool {
    let scan = if gfm {
        read.contains('[')
    } else {
        read.contains("]:") || read.contains("\"\"") || read.contains("''") || read.contains("()")
    };
    scan || read.contains('<') || super::super::gfm::misread_escapes(read)
}

pub(in crate::api) fn markdown_options(input: &str, gfm: bool) -> comrak::Options<'static> {
    let mut options = plain_options(input, gfm);
    options.parse.broken_link_callback = dotless_labels::resolver(input, gfm);
    options
}

/// `markdown_options` without the references that need a read of their own.
pub(super) fn plain_options(input: &str, gfm: bool) -> comrak::Options<'static> {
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

/// The Markdown body after its frontmatter, which goes to `sink`, and the options to read it.
pub(super) fn markdown_body<'i>(
    input: &'i str,
    gfm: bool,
    sink: &mut Sink,
) -> (&'i str, comrak::Options<'static>) {
    let Some((format, value, rest)) = split_frontmatter(input) else {
        return (input, markdown_body_options(input, gfm));
    };
    sink.frontmatter = Some((format, value));
    sink.body_line = input
        .get(..input.len() - rest.len())
        .map_or(0, |head| head.matches('\n').count());
    let mut options = markdown_options(rest, gfm);
    options.extension.front_matter_delimiter = None;
    (rest, options)
}

/// Markdown (`CommonMark`) or GFM to HTML with comrak, the cmark-gfm port.
pub(super) fn markdown_html(input: &str, gfm: bool, sink: &mut Sink) -> Result<String, Error> {
    let whole = input;
    let (input, mut options) = markdown_body(input, gfm, sink);
    options.extension.math_dollars = sink.math == Math::On;
    options.extension.math_code = sink.math == Math::On;
    // The lines the frontmatter took, for the source lines of the assessments.
    let base = frontmatter_lines(whole, input);
    sink.fence_line_base = base;
    let input = ended_lines(input);
    let repaired = gfm
        .then(|| super::indented_setext::rewrite(&input))
        .flatten();
    let input = repaired
        .as_ref()
        .map_or(input, |repair| repair.text.as_str().into());
    let (input, mut fences) = dialect::mask_fences(input, &mut options, sink);
    let input =
        gfm_directives::escape_invalid_titles(&input).map_or(input, std::borrow::Cow::Owned);
    let masks = source_masks::Masks::new(&input, gfm);
    let input = masks.source().unwrap_or(&input);
    let arena = comrak::Arena::new();
    let (mut text, mut shields) = recovered_source(input, &options, gfm);
    let mut reread = read_document(&arena, &text, &options, &sink.marker, gfm);
    let lazy = lazy_html::rewrite(reread.root, input, &options);
    if let Some(lazy) = &lazy {
        (text, shields) = recovered_source(lazy, &options, gfm);
        reread = read_document(&arena, &text, &options, &sink.marker, gfm);
    }
    let input = text.as_ref();
    let root = reread.root;
    let read = reread.text.as_deref().unwrap_or(input);
    definition_items::restore(root, read);
    let noted = collect_evidence(
        EvidenceRead {
            arena: &arena,
            root,
            read,
            input,
            options: &options,
            gfm,
            reread: &reread,
            shields: &shields,
            base,
            whole,
        },
        sink,
    )?;
    if let Some(repair) = &repaired {
        for assessed in &mut sink.assessments {
            assessed.remap_line(|line| {
                if line <= base {
                    line
                } else {
                    repair.original_line(line - base) + base
                }
            });
        }
    }
    // Uncalled notes are only in the tree that leaves them in place.
    record_lines(noted.unwrap_or(root), base, repaired.as_ref(), sink);
    let destinations = Destinations::new(&sink.marker).held(root, read);
    gfm_directives::loosen_spread_lists(root, &options);
    // Uncalled notes are only in the tree that leaves them in place.
    let notes = super::note_spacing::notes(noted.unwrap_or(root), read);
    let tight = transform_markdown_nodes(&arena, root, read, gfm, sink, &notes);
    if masks.source().is_some() {
        restore_evidence(sink, &|text| masks.restore_text(text));
    }
    if sink.math == Math::On {
        rewrite_math(&arena, root, read, &options);
    }
    dialect::read(&arena, root, read, sink, fences.as_mut());
    keep_alt_breaks(root);
    if options.extension.block_directive {
        gfm_directives::restore(
            &arena,
            root,
            read,
            gfm.then_some(sink.references.notes.as_slice()),
            &sink.references.title_links(),
        );
    }
    super::fence_options::restore(root);
    sink.cell_notes = std::mem::take(&mut reread.cell_notes);
    for assessed in &mut sink.assessments {
        assessed.read_back(|key| sink.cell_notes.label(key));
    }
    let out = destinations.restore(&format_read(root, &options, gfm)?);
    let out = masks.restore_text(&out).unwrap_or(out);
    Ok(mark_tight(&out, &tight))
}

/// The input lines of the fences in `root` and of the GFM table rows.
fn record_lines(
    root: comrak::nodes::Node<'_>,
    base: usize,
    repaired: Option<&super::indented_setext::Rewritten>,
    sink: &mut Sink,
) {
    let original = |line| repaired.map_or(line, |repair| repair.original_line(line));
    let fence_start = sink.fence_meta_lines.len();
    super::fence_meta::record(root, sink);
    for line in sink.fence_meta_lines.iter_mut().skip(fence_start) {
        *line = original(line.saturating_sub(base)) + base;
    }
    for row in &mut sink.table_rows {
        row.line = original(row.line) + base;
    }
}

fn frontmatter_lines(whole: &str, body: &str) -> usize {
    whole
        .get(..whole.len() - body.len())
        .map_or(0, |head| lf_endings(head).matches('\n').count())
}

#[derive(Clone, Copy)]
struct EvidenceRead<'a, 's> {
    arena: &'a comrak::Arena<'a>,
    root: comrak::nodes::Node<'a>,
    read: &'s str,
    input: &'s str,
    options: &'s comrak::Options<'static>,
    gfm: bool,
    reread: &'s super::notes::Reread<'a>,
    shields: &'s [usize],
    base: usize,
    whole: &'s str,
}

fn collect_evidence<'a>(
    work: EvidenceRead<'a, '_>,
    sink: &mut Sink,
) -> Result<Option<comrak::nodes::Node<'a>>, Error> {
    let EvidenceRead {
        arena,
        root,
        read,
        input,
        options,
        gfm,
        reread,
        shields,
        ..
    } = work;
    if list_cap::too_deep(root, read, options, gfm) {
        return Err(Error::import_input(
            from_of(gfm),
            ImportInputReason::TooDeep,
            "Foreign input exceeds the nesting limit of 200 levels",
        ));
    }
    let mut lost_image_links = repair_read(arena, root, read, options, gfm);
    let email_keys = reread.email_keys();
    if gfm {
        text_emails::link(arena, root, read, &email_keys);
    }
    let shields = mapped_shields(input, read, shields);
    drop_repeated_notes(root);
    keep_image_notes(arena, root, read);
    reference_tasks(root, read, gfm);
    collect_abbreviations(root, read, reread, sink);
    let noted = if gfm {
        uncalled_notes(
            arena,
            root,
            read,
            options,
            &email_keys,
            &mut lost_image_links,
        )
    } else {
        None
    };
    collect_references(work, noted, &shields, sink);
    if gfm {
        collect_assessments(work, noted, &email_keys, &mut lost_image_links, sink);
    }
    Ok(noted)
}

fn collect_abbreviations(
    root: comrak::nodes::Node<'_>,
    read: &str,
    reread: &super::notes::Reread<'_>,
    sink: &mut Sink,
) {
    if sink.abbreviations_on() && read.contains("*[") {
        sink.abbreviations = abbreviations::evidence(root, read);
        if reread.text.is_some() {
            for evidence in &mut sink.abbreviations {
                evidence.read_back(|text| reread.read_back(text));
            }
        }
    }
}

fn collect_references<'a>(
    work: EvidenceRead<'a, '_>,
    noted: Option<comrak::nodes::Node<'a>>,
    shields: &[usize],
    sink: &mut Sink,
) {
    if wants_reference_scan(work.read, work.gfm) {
        sink.references = super::super::gfm::collect(
            work.root,
            noted,
            work.read,
            shields,
            work.gfm,
            Some(work.reread.stand_in()),
        );
        if work.reread.text.is_some() {
            sink.references
                .read_back_sources(|text| work.reread.escaped_label(text));
            sink.references
                .read_back(|text| work.reread.read_back(text));
        }
    }
}

fn collect_assessments<'a>(
    work: EvidenceRead<'a, '_>,
    noted: Option<comrak::nodes::Node<'a>>,
    email_keys: &[(&str, u8)],
    lost_image_links: &mut Vec<assess::LostImageLink>,
    sink: &mut Sink,
) {
    let trees = noted.map_or_else(
        || {
            let mut trees = vec![work.root];
            trees.extend(repeated_notes(
                work.arena,
                work.root,
                work.read,
                work.options,
                email_keys,
                lost_image_links,
            ));
            trees
        },
        |noted| vec![noted],
    );
    sink.table_rows = super::excess_cells::rows(&trees, work.read, work.reread.pipe_split);
    for row in &mut sink.table_rows {
        row.read_back(|text| work.reread.read_back(text));
        row.read_back(|text| work.reread.cell_notes.authored(text));
    }
    sink.assessments = gfm_assessments(
        &trees,
        work.read,
        work.base,
        work.whole,
        sink,
        lost_image_links,
        email_keys,
    );
}

fn format_read(
    root: comrak::nodes::Node<'_>,
    options: &comrak::Options<'_>,
    gfm: bool,
) -> Result<String, Error> {
    let mut out = String::new();
    comrak::format_html(root, options, &mut out).map_err(|e| {
        Error::import_input(from_of(gfm), ImportInputReason::InvalidInput, e.to_string())
    })?;
    Ok(out)
}

/// The assessments of a GFM read; `base` is the count of frontmatter lines before `read`.
fn gfm_assessments(
    trees: &[comrak::nodes::Node<'_>],
    read: &str,
    base: usize,
    whole: &str,
    sink: &Sink,
    lost_image_links: &[assess::LostImageLink],
    escaped_keys: &[(&str, u8)],
) -> Vec<assess::Assessed> {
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
    assess::collect(
        trees,
        &lines,
        &sink.references.assessed,
        lost_image_links,
        frontmatter,
        escaped_keys,
    )
}

/// The text comrak reads and the escapes in it that shield an angle destination.
pub(super) fn recovered_source<'t>(
    input: &'t str,
    options: &comrak::Options<'_>,
    gfm: bool,
) -> (std::borrow::Cow<'t, str>, Vec<usize>) {
    if !gfm {
        return match recovery::shield_invalid_titles(input, options) {
            Some(text) => (text.into(), Vec::new()),
            None => (input.into(), Vec::new()),
        };
    }
    match gfm
        .then(|| recovery::recover_destinations(input, options))
        .flatten()
    {
        Some(recovered) => (recovered.text.into(), recovered.shields),
        None => (input.into(), Vec::new()),
    }
}

/// Reads the evidence taken from a rewritten source back to the authored text.
fn restore_evidence(sink: &mut Sink, restore: &dyn Fn(&str) -> Option<String>) {
    sink.references.read_back(restore);
    sink.references.restore_decoded_hrefs(restore);
    for evidence in &mut sink.abbreviations {
        evidence.read_back(restore);
    }
    for row in &mut sink.table_rows {
        row.read_back(restore);
    }
    for (_, value) in &mut sink.raw {
        if let Some(restored) = restore(value) {
            *value = restored;
        }
    }
    for assessed in &mut sink.assessments {
        assessed.read_back(restore);
    }
}

/// The constructs comrak reads apart from micromark and cmark-gfm, restored in a
/// fresh read of `read`; every tree the import reads or assesses needs them.
fn repair_read<'a>(
    arena: &'a comrak::Arena<'a>,
    root: comrak::nodes::Node<'a>,
    read: &str,
    options: &comrak::Options<'_>,
    gfm: bool,
) -> Vec<assess::LostImageLink> {
    list_cap::graft(arena, root, read, options);
    control_url::drop_control_autolinks(arena, root, read);
    control_url::recover_gfm(arena, root, read, gfm);
    if gfm {
        www_hosts::link(arena, root, read);
    }
    title_positions::restore(root, read);
    caret_images::restore(root, read);
    flatten_nested_links(arena, root, read)
}

/// The tree with every note definition in its place, when `root` misses one: comrak
/// drops a note nobody calls, and with it the blocks that say where it ends.
pub(super) fn uncalled_notes<'a>(
    arena: &'a comrak::Arena<'a>,
    root: comrak::nodes::Node<'a>,
    read: &str,
    options: &comrak::Options<'_>,
    email_keys: &[(&str, u8)],
    lost_image_links: &mut Vec<assess::LostImageLink>,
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
            lost_image_links.clear();
            note_read(arena, read, options, email_keys, lost_image_links)
        })
}

/// A GFM read that leaves every note definition in place, repaired as the import read is.
fn note_read<'a>(
    arena: &'a comrak::Arena<'a>,
    read: &str,
    options: &comrak::Options<'_>,
    email_keys: &[(&str, u8)],
    lost_image_links: &mut Vec<assess::LostImageLink>,
) -> comrak::nodes::Node<'a> {
    let mut options = options.clone();
    options.parse.leave_footnote_definitions = true;
    let brackets = super::escaped_note_brackets::rewrite(read);
    let source = brackets.as_ref().map_or(read, |(text, _)| text.as_str());
    let noted = comrak::parse_document(arena, source, &options);
    if let Some((_, key)) = brackets {
        super::escaped_note_brackets::settle(noted, key);
    }
    lost_image_links.extend(repair_read(arena, noted, read, &options, true));
    text_emails::link(arena, noted, read, email_keys);
    reference_tasks(noted, read, true);
    noted
}

/// The note definitions comrak dropped because their label repeats, read again in
/// place: each one the input wrote is a construct to assess (carve-rs#5747).
fn repeated_notes<'a>(
    arena: &'a comrak::Arena<'a>,
    root: comrak::nodes::Node<'a>,
    read: &str,
    options: &comrak::Options<'_>,
    email_keys: &[(&str, u8)],
    lost_image_links: &mut Vec<assess::LostImageLink>,
) -> Vec<comrak::nodes::Node<'a>> {
    use comrak::nodes::NodeValue;
    if !read.contains("[^") || !read.contains("]:") {
        return Vec::new();
    }
    let mut seen = std::collections::HashSet::new();
    let repeats = note_definition_labels(read, root)
        .into_iter()
        .any(|(start, end)| !seen.insert(label_fold(&read[start..end])));
    if !repeats {
        return Vec::new();
    }
    let start = |node: comrak::nodes::Node<'_>| {
        let pos = node.data.borrow().sourcepos.start;
        (pos.line, pos.column)
    };
    let is_note = |node: comrak::nodes::Node<'_>| {
        matches!(node.data.borrow().value, NodeValue::FootnoteDefinition(_))
    };
    let kept: std::collections::HashSet<_> = root
        .descendants()
        .filter(|&n| is_note(n))
        .map(start)
        .collect();
    let mut noted_links = Vec::new();
    let noted = note_read(arena, read, options, email_keys, &mut noted_links);
    // A dropped definition is assessed on its own, without the definitions in it that
    // `root` keeps; one inside a kept definition is a dropped root of its own.
    let dropped: Vec<_> = noted
        .descendants()
        .filter(|&n| is_note(n) && !kept.contains(&start(n)))
        .filter(|n| {
            n.ancestors()
                .skip(1)
                .find(|&a| is_note(a))
                .is_none_or(|a| kept.contains(&start(a)))
        })
        .collect();
    let retained: Vec<_> = dropped
        .iter()
        .flat_map(|d| d.descendants().skip(1))
        .filter(|&n| is_note(n) && kept.contains(&start(n)))
        .collect();
    for node in retained {
        node.detach();
    }
    let dropped_ids: std::collections::HashSet<_> = dropped
        .iter()
        .flat_map(|node| node.descendants())
        .filter(|&node| is_note(node))
        .map(|node| node_id(node))
        .collect();
    lost_image_links.extend(
        noted_links
            .into_iter()
            .filter(|link| link.in_notes(&dropped_ids)),
    );
    dropped
}

pub(super) fn transform_markdown_nodes<'a>(
    arena: &'a comrak::Arena<'a>,
    root: comrak::nodes::Node<'a>,
    input: &str,
    gfm: bool,
    sink: &mut Sink,
    notes: &[comrak::nodes::Node<'_>],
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
    let source_lines: Vec<_> = if wants_source_lines(input, gfm) {
        input.lines().collect()
    } else {
        Vec::new()
    };
    let semantic = semantic_tags::markup(&nodes, input, &source_lines, gfm);
    let input_lines: Vec<&str> = if notes.is_empty() {
        Vec::new()
    } else {
        input.split('\n').collect()
    };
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
            NodeValue::List(list) => {
                tight.push(super::note_spacing::settle(
                    node,
                    list.tight,
                    notes,
                    &input_lines,
                ));
            }
            _ if gfm => rewrite_gfm_node(arena, node, &value, &source_lines),
            _ => {}
        }
    }
    tight
}

/// GFM rewrites read source lines; `CommonMark` reads them only for a thematic break after a definition.
pub(super) fn wants_source_lines(input: &str, gfm: bool) -> bool {
    input.contains('[') && (gfm || input.contains("]:")) || gfm && input.contains("\t ")
}

/// LF line endings, and one after the last line: comrak misreads a last line without one (an angle destination,
/// an empty quote line in a fence).
fn ended_lines(input: &str) -> std::borrow::Cow<'_, str> {
    let mut input = lf_endings(input);
    if !input.is_empty() && !input.ends_with('\n') {
        input.to_mut().push('\n');
    }
    input
}

/// The GFM extensions whose reach or reading differs from comrak's.
pub(super) fn rewrite_gfm_node<'a>(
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
pub(super) fn follows_tight_paragraph(node: comrak::nodes::Node<'_>) -> bool {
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

pub(super) fn rewrite_source_node<'a>(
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
        NodeValue::Paragraph if orphan_thematic(node, source_lines) => {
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
pub(super) fn keep_alt_breaks(root: comrak::nodes::Node<'_>) {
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

pub(in crate::api) fn is_image(node: comrak::nodes::Node<'_>) -> bool {
    matches!(node.data.borrow().value, comrak::nodes::NodeValue::Image(_))
}

/// A raw span cannot end a content line in whitespace (carve#2804): the span keeps
/// its text without it, and the line is recorded as a degraded loss.
pub(super) fn trimmed_raw_span<'t>(
    sink: &mut Sink,
    text: &'t str,
    line: usize,
) -> std::borrow::Cow<'t, str> {
    let trimmed = without_line_end_space(text);
    if matches!(trimmed, std::borrow::Cow::Owned(_)) {
        for (at, (written, kept)) in text.split('\n').zip(trimmed.split('\n')).enumerate() {
            if kept.len() < written.len() {
                sink.trimmed_raw_lines.push(sink.body_line + line + at);
            }
        }
    }
    trimmed
}

/// The text a raw span keeps: its lines but the last without spaces and tabs at the end.
pub(in crate::api) fn without_line_end_space(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.contains(" \n") && !text.contains("\t\n") {
        return text.into();
    }
    let mut out = String::with_capacity(text.len());
    for part in text.split_inclusive('\n') {
        if let Some(content) = part.strip_suffix('\n') {
            out.push_str(content.trim_end_matches([' ', '\t']));
            out.push('\n');
        } else {
            out.push_str(part);
        }
    }
    out.into()
}

fn from_of(gfm: bool) -> ImportFormat {
    if gfm {
        ImportFormat::Gfm
    } else {
        ImportFormat::Markdown
    }
}
