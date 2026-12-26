//! The HTML importer of `import-html.md`: HTML text to a 0.2 tree and the
//! record of what the tree does not hold (C2-M-001, C2-M-080).

mod adapter;
mod alignment_classes;
mod page_breaks;
mod paste;
pub use alignment_classes::AlignmentClasses;
mod align;
mod alt;
pub(crate) use alt::line_end as alt_line_end;
pub(crate) mod attrs;
mod blocks;
mod cell_breaks;
mod css;
mod declarations;
mod docs_paste;
pub(crate) mod dom;
mod figure_repair;
mod forms;
mod inline;
pub(crate) use inline::spelled_url;
mod keys;
mod line_ends;
mod list_table;
pub(crate) mod list_table_hint;
pub(crate) mod literal;
mod node_kind;
pub(crate) mod notes;
pub(crate) mod open_stack;
pub(crate) mod parse;
pub(crate) mod raw_elements;
mod ref_attrs;
mod sections;
mod snippets;
mod template;
mod wide_tags;
pub(crate) use crate::shared_value as value;

use crate::api::{ByteRange, Entry};
use dom::{Dom, Id};
pub(crate) use forms::{probe_reference, spell_references};
use std::collections::{HashMap, HashSet};
use value::{Map, Value, arr, obj};

/// C2-A-171: the deepest foreign tree read; a list and its item take two
/// levels per block level, and inline content nests below.
pub(crate) const MAX_FOREIGN_DEPTH: usize = 2 * 200 + 200 + 16;
/// C2-B-190, C2-I-118: the block and inline nesting a reader accepts.
const MAX_NESTING: usize = 200;

/// Why an import gives no tree (C2-M-006), and the caller budget that ran out.
#[derive(Clone, Debug)]
pub(crate) struct Refused(pub String, pub Option<Limit>);

/// The tree as JSON and the importer's entries, in document order.
pub(crate) struct Imported {
    pub tree: Value,
    pub diagnostics: Vec<Entry>,
    /// The writer's facts of `tree`, gathered by the nesting check.
    pub facts: Option<crate::write::JsonFacts>,
}

#[derive(Clone)]
pub(crate) struct Cx {
    dom: Dom,
    raw_html: bool,
    /// C2-M-112: tables whose cells hold blocks become list tables.
    list_table: bool,
    alignment_classes: AlignmentClasses,
    /// Markdown and GFM through the hub: a block's edges keep U+000C (carve#7076).
    /// A source format through the hub: an empty term holds an empty line comment (carve#7156).
    edges: Edges,
    diagnostics: Vec<Entry>,
    root_lang: Option<String>,
    root_dir: Option<String>,
    notes: HashMap<String, notes::Note>,
    footnotes: Vec<Value>,
    abbreviations: HashMap<String, Value>,
    definitions: keys::Definitions,
    anchor_keys: HashSet<String>,
    /// C2-H-225: the definition attributes the `data-carve-ref-attrs` carriers named.
    ref_attrs: ref_attrs::RefAttrs,
    /// The attribute values whose line breaks are reported.
    joined_values: HashSet<(Id, String)>,
    templates: HashMap<Id, template::Template>,
    /// C2-H-217: the ordinals of the accepted snippet carriers.
    snippet_ordinals: HashSet<String>,
    /// Carrier elements accepted by a reader-order pass over this document.
    accepted_snippet_ids: Option<HashSet<Id>>,
    /// During a ranged-comment walk, the reader-order carrier decision.
    probe_accepted: Option<HashSet<Id>>,
    /// C2-M-113: the spans of the ranged comments.
    ranged: HashMap<Id, inline::Ranged>,
    /// C2-M-113: while ranges are measured, the nodes known to give nothing.
    probe_skip: Option<HashSet<Id>>,
    /// C2-M-113: while an element is read shallow, the element and the nodes asked for.
    probe_reads: Option<(Id, Vec<Id>)>,
    /// C2-H-186: the `<li>` elements a bare run gave a paragraph.
    bare_items: HashSet<Id>,
    /// A collapsed or shortcut HTML carrier reached the tree.
    reference_forms: usize,
    /// A reference whose key fits no definition label reached the tree.
    bracket_keys: usize,
    /// C2-M-101: the `tabsGroup` and `codeGroup` labels the HTML was rendered with.
    group_labels: [String; 2],
    /// carve#7250: the `<br>` of each attributed hard break, indexed by its [`inline::BREAK_SOURCE`].
    break_sources: Vec<Id>,
    /// Private source IDs were attached to imported inlines and need removing.
    source_ids: SourceTracking,
    /// Immediate children of this unwrapped element need their source identity carried.
    unwrapped_parent: Option<Id>,
    /// carve#7347: the first and last HTML node of each text and soft break, by [`inline::TEXT_SOURCE`].
    text_sources: Vec<(Id, Id)>,
    /// C2-M-118: the import made a figure group, so the nested-group repair runs.
    figure_groups: bool,
    /// C2-M-101: the caller's `labels`, for the generated admonition names.
    labels: crate::labels::Labels,
    line_ends: line_ends::LineEnds,
    /// What the caller's `maxNodes` leaves.
    spare_nodes: Option<usize>,
    copy_budget: line_ends::CopyBudget,
    /// A budget ran out while the tree was built.
    refused: Option<Refused>,
    /// C2-A-195: the caller's input format, which the document's `carve.source` records.
    source_format: crate::api::ImportFormat,
}

/// Which edge whitespace a block of the input drops, and whether the HTML
/// came from a source format through the hub.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Edges {
    /// HTML input: HTML whitespace, U+000C included.
    Html,
    /// Djot through the hub: HTML whitespace.
    Djot,
    /// `CommonMark` strips spaces and tabs at a block's edges, not U+000C.
    Markdown,
}

#[derive(Clone, Copy)]
enum SourceTracking {
    Empty,
    Present,
}

/// The codes of C2-M-083.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Code {
    AttributeDropped,
    CarrierIgnored,
    DestinationDenied,
    ElementDropped,
    ElementMapped,
    StructureRepaired,
    WhitespaceNormalized,
    /// A line break in an attribute value, which a source format authors as a title.
    ValueLineBreak,
    SnippetScopeLoss,
}

impl Code {
    const fn name(self) -> &'static str {
        match self {
            Self::AttributeDropped => "import-attribute-dropped",
            Self::CarrierIgnored => "import-carrier-ignored",
            Self::DestinationDenied => "import-destination-denied",
            Self::ElementDropped => "import-element-dropped",
            Self::ElementMapped => "import-element-mapped",
            Self::StructureRepaired => "import-structure-repaired",
            Self::WhitespaceNormalized | Self::ValueLineBreak => "import-whitespace-normalized",
            Self::SnippetScopeLoss => "snippet-scope-loss",
        }
    }
}

impl Cx {
    /// C2-M-066: raw descendants inside code can hold active HTML, so text flattening must respect the raw policy.
    fn code_value(&mut self, id: Id) -> String {
        let mut out = String::new();
        let mut pending = vec![id];
        while let Some(node) = pending.pop() {
            match &self.dom.node(node).kind {
                dom::Kind::Text(value) => out.push_str(value),
                dom::Kind::Comment(_) => {
                    self.keeps_raw(node);
                }
                dom::Kind::Element { .. } => {
                    let raw = self.dom.is(node, "input")
                        || attrs::is_raw_span(&self.dom, node)
                        || attrs::treatment(&self.dom, node) == attrs::Treatment::Raw;
                    if raw {
                        if self.keeps_raw(node) {
                            out.push_str(&self.dom.plain(node));
                        }
                    } else {
                        pending.extend(self.dom.children(node).iter().rev().copied());
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn new(dom: Dom, raw_html: bool) -> Self {
        Self {
            dom,
            raw_html,
            list_table: false,
            alignment_classes: AlignmentClasses::default(),
            edges: Edges::Html,
            diagnostics: Vec::new(),
            root_lang: None,
            root_dir: None,
            notes: HashMap::new(),
            footnotes: Vec::new(),
            abbreviations: HashMap::new(),
            definitions: keys::Definitions::default(),
            anchor_keys: HashSet::new(),
            ref_attrs: ref_attrs::RefAttrs::default(),
            joined_values: HashSet::new(),
            templates: HashMap::new(),
            snippet_ordinals: HashSet::new(),
            accepted_snippet_ids: None,
            probe_accepted: None,
            ranged: HashMap::new(),
            probe_skip: None,
            probe_reads: None,
            bare_items: HashSet::new(),
            reference_forms: 0,
            bracket_keys: 0,
            group_labels: ["tabsGroup", "codeGroup"].map(|key| label(None, key)),
            break_sources: Vec::new(),
            source_ids: SourceTracking::Empty,
            unwrapped_parent: None,
            text_sources: Vec::new(),
            figure_groups: false,
            labels: crate::labels::Labels::default(),
            line_ends: line_ends::LineEnds::Keep,
            spare_nodes: None,
            copy_budget: line_ends::CopyBudget::of(0),
            refused: None,
            source_format: crate::api::ImportFormat::Html,
        }
    }

    /// C2-M-081: the lower-case tag name, or `#comment`, `#text` or `#doctype`.
    fn foreign_type(&self, id: Id) -> String {
        match &self.dom.node(id).kind {
            dom::Kind::Element { name, .. } => str::to_ascii_lowercase(name),
            dom::Kind::Text(_) => "#text".into(),
            dom::Kind::Comment(_) => "#comment".into(),
            _ => "#doctype".into(),
        }
    }

    pub(crate) fn report(&mut self, id: Id, code: Code, message: impl Into<String>) {
        let span = self.dom.located(id);
        let foreign = self.foreign_type(id);
        self.finding(code, foreign, message.into(), span);
    }

    fn finding(
        &mut self,
        code: Code,
        foreign: String,
        message: String,
        span: Option<(usize, usize)>,
    ) {
        // The library's own line breaks are no whitespace of a source format.
        if code == Code::WhitespaceNormalized && self.edges != Edges::Html {
            return;
        }
        // C2-M-020: whitespace normalization changes no visible text.
        let severity = if matches!(code, Code::WhitespaceNormalized | Code::ValueLineBreak) {
            "hint"
        } else {
            "warning"
        };
        self.diagnostics.push(Entry {
            code: code.name().into(),
            severity: severity.into(),
            channel: "render-loss".into(),
            message,
            path: None,
            range: span.map(|(s, e)| ByteRange {
                start_offset: s,
                end_offset: e,
            }),
            file: None,
            foreign_type: Some(foreign),
            assessment: None,
            included_by: Vec::new(),
            holds_fallback: false,
        });
    }

    /// C2-H-114: a carrier the HTML around it contradicts is not read (C2-M-009).
    pub(crate) fn ignored_carrier(&mut self, id: Id, name: &str, reason: &str) {
        self.report(
            id,
            Code::CarrierIgnored,
            format!("Carrier {name} ignored: {reason}"),
        );
    }

    /// The string a `labels` key gave the render.
    fn label(&self, key: &str) -> String {
        label(Some(&self.labels), key)
    }

    fn kids(&self, id: Id) -> Vec<Id> {
        self.dom.children(id).to_vec()
    }
}

/// C2-M-002: a document starts, after leading ASCII whitespace and comments,
/// with `<!doctype` or `<html`.
fn is_full_document(input: &str) -> bool {
    let mut at = 0;
    let bytes = input.as_bytes();
    while let Some(&b) = bytes.get(at) {
        if matches!(b, b' ' | b'\t' | b'\n' | b'\x0c' | b'\r') {
            at += 1;
        } else if input.get(at..).is_some_and(|r| r.starts_with("<!--")) {
            let Some(end) = input.get(at + 4..).and_then(|r| r.find("-->")) else {
                return false;
            };
            at += 4 + end + 3;
        } else {
            break;
        }
    }
    let head: String = input
        .get(at..)
        .unwrap_or("")
        .chars()
        .take(9)
        .collect::<String>()
        .to_ascii_lowercase();
    head == "<!doctype" || head.starts_with("<html")
}

/// `importDocument` for HTML (C2-M-001): the tree as JSON and the record.
#[cfg(test)]
pub(crate) fn import_html(
    input: &str,
    raw_html: bool,
    note_pass: bool,
) -> Result<Imported, Refused> {
    build(
        input,
        parse_html(input)?,
        raw_html,
        if note_pass {
            crate::api::ImportAdapter::Word
        } else {
            crate::api::ImportAdapter::Generic
        },
        false,
        Edges::Html,
        BuildOptions {
            labels: None,
            alignment_classes: None,
            from: crate::api::ImportFormat::Html,
        },
    )
}

/// The parsed input of [`build`]. Parsing does not recurse, so it runs on any stack.
pub(crate) struct ParseResult {
    dom: Dom,
    full: bool,
    /// The deepest node of the parsed tree, which bounds the recursion of [`build`].
    pub depth: usize,
    /// What the caller's `maxNodes` leaves for the nodes the build adds.
    spare_nodes: Option<usize>,
    copy_budget: line_ends::CopyBudget,
}

impl ParseResult {
    /// C2-M-119: the copy budget follows `source`, the text the caller imports, not the HTML made from it.
    pub(crate) fn draw_on(&mut self, source: &str) {
        self.copy_budget = line_ends::CopyBudget::of(source.len());
    }

    pub(crate) fn dom_mut(&mut self) -> &mut Dom {
        &mut self.dom
    }
}

/// The parse half of an import.
pub(crate) fn parse_html(input: &str) -> Result<ParseResult, Refused> {
    within_engine_depth(parse_dom(input, true))
}

/// [`parse_html`] without the engine's depth guard, for a caller budget that runs first. With `guarded`, input past
/// that guard is not parsed to its end; a caller that makes the tree shallower first needs all of it.
pub(crate) fn parse_dom(input: &str, guarded: bool) -> ParseResult {
    let full = is_full_document(input);
    // `html` and `body` do not count for a caller's depth budget.
    let limit = if guarded {
        MAX_FOREIGN_DEPTH + 2
    } else {
        usize::MAX
    };
    let dom = if full {
        parse::document_within(input, limit)
    } else {
        parse::fragment_within(input, limit)
    };
    let depth = dom.depth(dom.root);
    ParseResult {
        dom,
        full,
        depth,
        spare_nodes: None,
        copy_budget: line_ends::CopyBudget::of(input.len()),
    }
}

/// The engine's own depth guard of [`parse_html`].
pub(crate) fn within_engine_depth(parsed: ParseResult) -> Result<ParseResult, Refused> {
    if parsed.depth > MAX_FOREIGN_DEPTH {
        return Err(Refused(
            format!("Foreign input exceeds the engine tree depth limit of {MAX_FOREIGN_DEPTH}"),
            None,
        ));
    }
    Ok(parsed)
}

/// The caller budget of an HTML import that ran out first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Limit {
    Nodes,
    Depth,
}

/// C2-M-114 and carve-js#5846: charge parsed nodes and every extra table slot
/// before either ordinary or list-table construction can expand a span, and
/// measure element nesting from the body's top level (`html`, `head` and
/// `body` do not count; text and comments are leaves).
pub(crate) fn within_budget(
    parsed: &mut ParseResult,
    max_nodes: Option<usize>,
    max_depth: Option<usize>,
) -> Result<(), Limit> {
    if max_nodes.is_none() && max_depth.is_none() {
        return Ok(());
    }
    let count = walk_budget(&parsed.dom, max_nodes, max_depth)?;
    let Some(limit) = max_nodes else {
        return Ok(());
    };
    // The extra table slots come after the walk, as carve-js charges them while it builds the table.
    let dom = &parsed.dom;
    let remaining = remaining_rows(dom);
    let mut count = count;
    for id in 1..dom.nodes.len() {
        count = count.saturating_add(extra_slots(dom, &remaining, id));
        if count > limit {
            return Err(Limit::Nodes);
        }
    }
    parsed.spare_nodes = Some(limit.saturating_sub(count));
    Ok(())
}

/// Counts the nodes and measures element depth in carve-js's order: a stack
/// of the top nodes, each node's children and then its template content
/// pushed in order, the last one taken first.
fn walk_budget(
    dom: &Dom,
    max_nodes: Option<usize>,
    max_depth: Option<usize>,
) -> Result<usize, Limit> {
    let mut pending: Vec<(Id, usize)> = Vec::new();
    push_children(dom, dom.root, 0, &mut pending);
    let mut count = 0usize;
    while let Some((id, parent)) = pending.pop() {
        count = count.saturating_add(1);
        if max_nodes.is_some_and(|limit| count > limit) {
            return Err(Limit::Nodes);
        }
        let depth = match dom.tag(id) {
            None => continue,
            Some("html" | "head" | "body") => parent,
            Some(_) => parent + 1,
        };
        if max_depth.is_some_and(|limit| depth > limit) {
            return Err(Limit::Depth);
        }
        push_children(dom, id, depth, &mut pending);
        if let Some(content) = dom.node(id).content {
            push_children(dom, content, depth, &mut pending);
        }
    }
    Ok(count)
}

fn push_children(dom: &Dom, id: Id, depth: usize, pending: &mut Vec<(Id, usize)>) {
    pending.extend(dom.children(id).iter().map(|&child| (child, depth)));
}

/// For each row, the rows of its group from it to the end, which bound a rowspan.
fn remaining_rows(dom: &Dom) -> Vec<usize> {
    let mut remaining = vec![1usize; dom.nodes.len()];
    for id in 1..dom.nodes.len() {
        if !matches!(dom.tag(id), Some("thead" | "tbody" | "tfoot" | "table")) {
            continue;
        }
        let rows: Vec<Id> = dom
            .children(id)
            .iter()
            .copied()
            .filter(|&child| dom.is(child, "tr"))
            .collect();
        for (index, row) in rows.iter().enumerate() {
            if let Some(slot) = remaining.get_mut(*row) {
                *slot = rows.len() - index;
            }
        }
    }
    remaining
}

/// The table slots a cell covers past its own.
fn extra_slots(dom: &Dom, remaining: &[usize], id: Id) -> usize {
    // A foreign `td` (inside `<svg>`) builds no table.
    if !matches!(dom.tag(id), Some("td" | "th")) || !dom.is_html(id) {
        return 0;
    }
    let columns = usize::try_from(blocks::html_span(dom.attr(id, "colspan"), 1_000).unwrap_or(1))
        .unwrap_or(1);
    let rows = usize::try_from(blocks::html_span(dom.attr(id, "rowspan"), 65_534).unwrap_or(1))
        .unwrap_or(1);
    let available = dom
        .parent(id)
        .and_then(|row| remaining.get(row))
        .copied()
        .unwrap_or(1);
    columns.saturating_mul(rows.min(available)) - 1
}

/// The tree half of an import, recursing once per level of `parsed`.
/// The string a `labels` key gave the render: the caller's map, then the default.
fn label(labels: Option<&crate::labels::Labels>, key: &str) -> String {
    labels
        .and_then(|map| map.get(key))
        .or_else(|| {
            crate::tables::DEFAULT_LABELS
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| *v)
        })
        .unwrap_or_default()
        .to_string()
}

#[derive(Clone, Copy)]
pub(crate) struct BuildOptions<'a> {
    pub labels: Option<&'a crate::labels::Labels>,
    pub alignment_classes: Option<&'a AlignmentClasses>,
    pub from: crate::api::ImportFormat,
}

pub(crate) fn build(
    input: &str,
    parsed: ParseResult,
    raw_html: bool,
    adapter: crate::api::ImportAdapter,
    list_table: bool,
    edges: Edges,
    options: BuildOptions<'_>,
) -> Result<Imported, Refused> {
    let BuildOptions {
        labels,
        alignment_classes,
        from,
    } = options;
    let ParseResult {
        mut dom,
        full,
        spare_nodes,
        copy_budget,
        ..
    } = parsed;
    paste::normalize(&mut dom, adapter, raw_html);
    let mut cx = Cx::new(dom, raw_html);
    cx.group_labels = ["tabsGroup", "codeGroup"].map(|key| label(labels, key));
    cx.labels = labels.cloned().unwrap_or_default();
    cx.list_table = list_table;
    cx.alignment_classes = alignment_classes.cloned().unwrap_or_default();
    cx.edges = edges;
    cx.source_format = from;
    cx.spare_nodes = spare_nodes;
    cx.copy_budget = copy_budget;
    if !full {
        fragment_body(input, &mut cx);
    }
    let top = cx.kids(cx.dom.root);
    notes::collect(&mut cx, &top);
    root_language(&mut cx, &top);
    for &child in &top {
        audit(&mut cx, child);
    }
    template::collect(&mut cx, &top);
    cx.ranged = inline::ranged_comments(&mut cx);
    let mut children = match top.first() {
        Some(&first) => blocks::flow(&mut cx, &top, first, blocks::Reader::DocumentChild),
        None => Vec::new(),
    };
    if let Some(refused) = cx.refused.take() {
        return Err(refused);
    }
    if !cx.text_sources.is_empty() {
        inline::strip_text_sources(&mut children);
        inline::strip_text_sources(&mut cx.footnotes);
    }
    if cx.figure_groups {
        // Before the definition probe, which reads the tree and refuses the origin marks.
        let mut notes = std::mem::take(&mut cx.footnotes);
        figure_repair::repair_nested_groups(&mut cx, &mut children);
        figure_repair::repair_nested_groups(&mut cx, &mut notes);
        cx.footnotes = notes;
    }
    let mut definitions = blocks::rebuilt_definitions(&cx, &children);
    blocks::spell_anchors(&mut definitions, [&mut children, &mut cx.footnotes]);
    let definitions = keys::inline_bracket_keys(&mut cx, &mut children, definitions);
    if cx.ref_attrs.any_given() {
        let kept: HashSet<&str> = definitions
            .iter()
            .filter_map(|d| d["key"].as_str())
            .collect();
        cx.restore_unheld(&mut children, &kept);
        let mut notes = std::mem::take(&mut cx.footnotes);
        cx.restore_unheld(&mut notes, &kept);
        cx.footnotes = notes;
    }
    let mut all = children;
    all.extend(definitions);
    all.append(&mut cx.footnotes);
    if matches!(cx.source_ids, SourceTracking::Present) {
        inline::strip_sources(&mut all);
    }
    if edges == Edges::Html {
        if cx.reference_forms > 0 {
            forms::spell_reference_forms(&mut cx, &mut all);
        }
        fill_empty_notes(&mut all);
    }
    let tree = document_of(&cx, all);
    let nests = |kind: &str| {
        (
            crate::reader::is_block(kind),
            crate::reader::is_inline_container(kind),
        )
    };
    let Some(facts) = crate::write::JsonFacts::checked(&tree, MAX_NESTING, nests) else {
        return Err(Refused(
            format!("Foreign input exceeds the nesting limit of {MAX_NESTING} levels"),
            None,
        ));
    };
    Ok(Imported {
        tree,
        diagnostics: cx.diagnostics,
        facts: Some(facts),
    })
}

/// C2-M-063: a note left without blocks after the HTML import holds the
/// spellable paragraph of `[^key]: {%%}`. Run after the source-format hub so
/// its own empty-note spelling remains intact.
pub(crate) fn fill_empty_notes(children: &mut [Value]) {
    for node in children {
        if node.get("type").and_then(Value::as_str) != Some("footnote") {
            continue;
        }
        if let Some(blocks) = node.get_mut("children").and_then(Value::as_array_mut)
            && blocks.is_empty()
        {
            blocks.push(obj! {
                "type" => "paragraph",
                "children" => arr![obj! { "type" => "comment", "form" => "braced", "value" => "" }]
            });
        }
    }
}

fn document_of(cx: &Cx, children: Vec<Value>) -> Value {
    let mut doc = Map::new();
    doc.insert("type".into(), "document".into());
    doc.insert("astVersion".into(), "3.0".into());
    doc.insert("children".into(), Value::Array(children));
    if let Some(lang) = &cx.root_lang {
        doc.insert("lang".into(), lang.clone().into());
    }
    if let Some(dir) = &cx.root_dir {
        doc.insert("dir".into(), dir.clone().into());
    }
    doc.insert(
        "extensions".into(),
        arr![
            obj! { "name" => "carve.source", "version" => "1", "required" => false, "slots" => Vec::<Value>::new() },
            obj! { "name" => "carve.style", "version" => "1", "required" => false, "slots" => Vec::<Value>::new() },
        ],
    );
    doc.insert(
        "data".into(),
        obj! { "carve.source" => obj! {
            "format" => cx.source_format.name(),
            "locator" => obj! { "part" => "input" },
            "importer" => obj! { "name" => "carve-import", "version" => "0.0.0" },
        }},
    );
    Value::Object(doc)
}

/// C2-M-004: a fragment that holds a `<body>` tag gives its `lang` and `dir`.
fn fragment_body(input: &str, cx: &mut Cx) {
    let lower = input.to_ascii_lowercase();
    let has_body = lower.match_indices("<body").any(|(i, _)| {
        lower
            .as_bytes()
            .get(i + 5)
            .is_some_and(|b| b.is_ascii_whitespace() || *b == b'>')
    });
    if !has_body {
        return;
    }
    let doc = parse::document(input);
    let Some(html) = doc
        .children(doc.root)
        .iter()
        .copied()
        .find(|&n| doc.is(n, "html"))
    else {
        return;
    };
    let Some(body) = doc.elements(html).into_iter().find(|&n| doc.is(n, "body")) else {
        return;
    };
    let Some(span) = doc.node(body).span else {
        return;
    };
    let names: Vec<(String, String)> = doc.attrs(body).to_vec();
    for (name, value) in &names {
        if name != "lang" && name != "dir" && attrs::dropped_attribute(name, value).is_none() {
            cx.finding(
                Code::AttributeDropped,
                "body".into(),
                format!("Attribute {name} of body dropped"),
                Some(span),
            );
        }
    }
    if let Some(lang) = doc.attr(body, "lang").filter(|l| !l.is_empty()) {
        cx.root_lang = Some(lang.to_string());
    }
    if let Some(dir) = attrs::direction_of(doc.attr(body, "dir")) {
        cx.root_dir = Some(dir.to_string());
    }
}

fn root_language(cx: &mut Cx, top: &[Id]) {
    let Some(html) = top.iter().copied().find(|&n| cx.dom.is(n, "html")) else {
        return;
    };
    let body = cx
        .dom
        .elements(html)
        .into_iter()
        .find(|&n| cx.dom.is(n, "body"));
    let pick = |name: &str| {
        body.and_then(|b| cx.dom.attr(b, name))
            .or_else(|| cx.dom.attr(html, name))
            .map(str::to_string)
    };
    let lang = pick("lang");
    let dir = pick("dir");
    if let Some(lang) = lang.filter(|l| !l.is_empty()) {
        cx.root_lang = Some(lang);
    }
    if let Some(dir) = attrs::direction_of(dir.as_deref()) {
        cx.root_dir = Some(dir.to_string());
    }
}

/// The elements that never reach the tree as elements, with their content.
fn silent(cx: &Cx, id: Id) -> bool {
    let kind = attrs::treatment(&cx.dom, id);
    kind == attrs::Treatment::Drop
        || kind == attrs::Treatment::Raw
        || attrs::is_raw_span(&cx.dom, id)
        || cx.dom.is(id, "input")
}

/// C2-M-052, C2-M-054: every attribute the tree cannot keep, once; markup
/// inside code and math is dropped unread.
fn audit(cx: &mut Cx, id: Id) {
    let mut pending = vec![id];
    while let Some(n) = pending.pop() {
        if !cx.dom.is_element(n) || silent(cx, n) {
            continue;
        }
        let list = cx.dom.attrs(n).to_vec();
        for (name, value) in &list {
            if cx.edges == Edges::Djot
                && cx.dom.is(n, "img")
                && name == crate::jotdown::html::DJOT_ALT_CARRIER
            {
                continue;
            }
            if let Some(reason) = attrs::dropped_attribute(name, value) {
                cx.report(
                    n,
                    Code::AttributeDropped,
                    format!("Attribute {name} dropped: {reason}"),
                );
            }
        }
        if matches!(cx.dom.tag(n), Some("math" | "pre" | "code")) {
            continue;
        }
        pending.extend(cx.dom.children(n).iter().rev());
    }
}
