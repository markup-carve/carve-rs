//! The HTML renderer (C2-H): a resolved tree to an HTML fragment.

mod abbreviation;
mod fragments;
pub(crate) use fragments::{IndependentFragments, render_block_fragments};
pub mod attrs;
mod block;
mod code_block_callback;
mod host_node;
pub(crate) use host_node::{NodeOrigin, wraps_fallback};
mod derived;
mod destination;
mod document;
mod dropped_attribute;
mod extension_loss;
pub(crate) use extension_loss::ExtensionLoss;
pub(crate) use destination::{DestinationLoss, DestinationOrigin};
pub mod esc;
pub(crate) mod ext_output;
pub(crate) use ext_output::{ExtensionHook, Hooked};
mod index;
mod inline;
mod reserved;
mod snippets;
pub(crate) use index::{Allocated, allocated_ids, document_target_texts, xref_targets_with_quotes};
pub(crate) use dropped_attribute::{DroppedAttributes, OwnSource};
mod notes;
pub(crate) mod profile;
mod table;
mod task;
pub(crate) use task::blocks_text;
pub mod url;
pub(crate) use inline::CORE_SEMANTIC_KEYS;
pub(crate) use inline::{bare_or_quoted, block_text};

use crate::ast::{Document, LinkReferenceDefinition, Node, XrefDisplay};
use crate::hash::{AddrMap, AddrSet};
use crate::include::Place;
use crate::options::RenderOptions;
use crate::render_service::{CanonicalSpeller, SpellingLoss};
use crate::resolve::order::Order;

use crate::source::SourceView;
use attrs::{El, Filter};
use derived::DerivedBudget;

use std::collections::{HashMap, HashSet};

/// Renders a resolved tree (C2-H-001).
#[must_use]
#[cfg(any(test, carve_internal))]
pub fn render(doc: &Document<'_>, opts: &RenderOptions) -> String {
    let mut r = Renderer::new(doc, opts, &crate::STANDARD_SPELLER);
    r.document();
    r.out
}

/// Renders and returns the render losses beside the HTML (C2-H-132).
#[cfg(any(test, carve_internal))]
#[must_use]
pub fn render_with_losses(doc: &Document<'_>, opts: &RenderOptions) -> (String, Vec<&'static str>) {
    let (html, losses, _) = render_with_details(doc, opts);
    (html, losses)
}

#[cfg(any(test, carve_internal))]
pub(crate) fn render_with_details(
    doc: &Document<'_>,
    opts: &RenderOptions,
) -> (String, Vec<&'static str>, Option<usize>) {
    let mut r = Renderer::new(doc, opts, &crate::STANDARD_SPELLER);
    r.document();
    (r.out, r.losses, r.derived.failure())
}

/// The HTML of a tree render, its losses and the records that name what each loss is about.
pub(crate) struct TreeParts {
    pub html: String,
    pub losses: Vec<&'static str>,
    pub derived: Option<usize>,
    /// The range, the file and the budget of the node `derived` names (C2-H-201).
    pub derived_loss: Option<DerivedLoss>,
    /// C2-H-208: the first heading a shift raised above 6, as a position and a file.
    pub shift: crate::heading_shift::Found,
    /// The includes the render wrote as text.
    pub includes: Vec<Place>,
    /// The expanded includes under `roundtrip` (C2-N-079).
    pub expanded: Vec<Place>,
    pub extensions: Vec<ExtensionLoss>,
    pub destinations: Vec<DestinationLoss>,
    pub profiles: Vec<ProfileLoss>,
    pub raws: Vec<RawLoss>,
    pub carriers: Vec<CarrierLoss>,
    pub spellings: Vec<(usize, SpellingLoss)>,
    /// The losses of returned content: the extension node of each and its path below that node.
    pub returned: Vec<(usize, String)>,
    /// The path of each loss site, for returned content, whose tree is dropped.
    pub paths: HashMap<usize, String>,
    /// The note marks of returned content in a link, which stand behind that link.
    pub pending: String,
}

/// The included file of a position. A slot rendered apart is not in `files`, and its positions name their files.
fn file_name(
    files: Option<&crate::resolve::files::Files<'_>>,
    arena: Option<&crate::Arena>,
    pos: Option<&crate::ast::Pos>,
) -> Option<String> {
    let pos = pos?;
    let known = files.and_then(|files| files.file_of_pos(pos));
    known.map(str::to_string).or_else(|| Some(arena?.file_of(pos.file?)?.to_string()))
}

/// [`render_with_details`] of a supplied tree with its include files and host renderers.
pub(crate) fn render_tree_parts<'a>(
    doc: &Document<'a>,
    arena: &crate::Arena,
    opts: &RenderOptions,
    files: Option<&crate::resolve::files::Files<'a>>,
    hook: Option<&dyn ExtensionHook>,
    shift_override: Option<crate::heading_shift::Found>,
    source: Option<&str>,
) -> TreeParts {
    let mut parts = render_body_parts(doc, arena, opts, files, hook, shift_override, None, source);
    parts.expanded = report_expanded(files, &mut parts.losses);
    parts
}

/// C2-N-079: reports the expanded includes `files` lists under `roundtrip`.
fn report_expanded(files: Option<&crate::resolve::files::Files<'_>>, losses: &mut Vec<&'static str>) -> Vec<Place> {
    let expanded = files.map_or_else(Vec::new, |files| files.expanded.clone());
    losses.extend(expanded.iter().map(|_| "include-expanded-roundtrip"));
    expanded
}

/// [`render_tree_parts`] of a block body nested at `body_depth`, as the
/// body of a container renders it (C2-H-042).
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_body_parts<'a>(
    doc: &Document<'a>,
    arena: &crate::Arena,
    opts: &RenderOptions,
    files: Option<&crate::resolve::files::Files<'a>>,
    hook: Option<&dyn ExtensionHook>,
    shift_override: Option<crate::heading_shift::Found>,
    body_depth: Option<usize>,
    source: Option<&str>,
) -> TreeParts {
    let mut r = Renderer::build(doc, opts, true, files, &crate::STANDARD_SPELLER);
    r.src = source.map(SourceView::direct);
    r.hook = hook;
    if let Some(hook) = hook {
        r.inherit(hook.enclosing());
    }
    r.arena = Some(arena);
    if opts.smart_typography && hook.is_some_and(|h| h.quotes().is_some()) {
        r.xref_text.clear();
        r.targets();
    }
    r.shift_override = shift_override;
    r.body_depth = body_depth;
    r.document();
    let (notes, placing) = (std::mem::take(&mut r.order.notes), r.placing);
    let mut parts = TreeParts {
        html: r.out,
        losses: r.losses,
        derived: r.derived.failure(),
        derived_loss: r.derived_loss,
        shift: r.shift_loss,
        includes: r.include_losses,
        expanded: Vec::new(),
        extensions: r.extension_losses,
        destinations: r.destination_losses,
        profiles: r.profile_losses,
        raws: r.raw_losses,
        carriers: r.carrier_losses,
        spellings: r.spelling_losses,
        returned: r.returned_losses,
        paths: HashMap::new(),
        pending: r.pending,
    };
    extension_loss::attributes_behind_extensions(&mut parts, doc.children, &notes, placing);
    parts
}

/// Renders with losses while retaining the matching UTF-8 source text for
/// degraded inline nodes. For a tree parsed from bytes, use
/// [`render_with_losses_source_bytes`] (C2-B-218).
#[must_use]
#[cfg(any(test, carve_internal))]
pub fn render_with_losses_source(
    doc: &Document<'_>,
    opts: &RenderOptions,
    src: &str,
) -> (String, Vec<&'static str>) {
    if opts.profile != crate::options::Profile::Full && src.contains('\0') {
        let normalized = crate::source::Source::new(src);
        render_mapped_source(doc, None, opts, normalized.render_view(), true, None)
    } else {
        render_source(doc, None, opts, src, true, None, true)
    }
}

/// C2-B-218: renders a tree parsed from the same byte source, retaining its
/// original byte positions when a profile degrades inline nodes.
#[must_use]
#[cfg(any(test, carve_internal))]
pub fn render_with_losses_source_bytes(
    doc: &Document<'_>,
    opts: &RenderOptions,
    src: &[u8],
) -> (String, Vec<&'static str>) {
    let normalized = crate::source::Source::from_bytes(src);
    render_mapped_source(doc, None, opts, normalized.render_view(), true, None)
}

/// `render_with_losses_source`; `ordered` false when resolve found no note,
/// cross-reference or titled block, so the renderer needs no order of its own.
/// `key_values` false promises that no node of `doc` has key-value attributes.
pub(crate) fn render_source(
    doc: &Document<'_>,
    arena: Option<&crate::Arena>,
    opts: &RenderOptions,
    src: &str,
    ordered: bool,
    details: Option<&mut LossDetails>,
    key_values: bool,
) -> (String, Vec<&'static str>) {
    let mut r = Renderer::with_order(doc, opts, ordered, &crate::STANDARD_SPELLER);
    r.src = Some(SourceView::direct(src));
    r.arena = arena;
    r.document_with(key_values);
    if let Some(details) = details {
        details.extend(&mut r);
    }
    (r.out, r.losses)
}

/// `render_source` of a tree whose includes were expanded and flattened.
pub(crate) fn render_files<'a>(
    doc: &Document<'a>,
    arena: &crate::Arena,
    opts: &RenderOptions,
    src: SourceView<'_>,
    files: &crate::resolve::files::Files<'a>,
    details: Option<&mut LossDetails>,
) -> (String, Vec<&'static str>) {
    let mut r = Renderer::build(doc, opts, true, Some(files), &crate::STANDARD_SPELLER);
    r.src = Some(src);
    r.arena = Some(arena);
    r.document();
    let expanded = report_expanded(Some(files), &mut r.losses);
    if let Some(details) = details {
        details.extend(&mut r);
        details.expanded = expanded;
    }
    (r.out, r.losses)
}

pub(crate) fn render_mapped_source(
    doc: &Document<'_>,
    arena: Option<&crate::Arena>,
    opts: &RenderOptions,
    src: SourceView<'_>,
    ordered: bool,
    details: Option<&mut LossDetails>,
) -> (String, Vec<&'static str>) {
    let mut r = Renderer::with_order(doc, opts, ordered, &crate::STANDARD_SPELLER);
    r.src = Some(src);
    r.arena = arena;
    r.document();
    if let Some(details) = details {
        details.extend(&mut r);
    }
    (r.out, r.losses)
}

pub(crate) struct RawLoss {
    pub kind: &'static str,
    pub format: String,
    pub pos: Option<crate::ast::Pos>,
    pub file: Option<String>,
    /// The raw node by slot address, and its tree path (C2-A-173).
    pub site: usize,
    pub path: Option<String>,
}

pub(crate) struct CarrierLoss {
    pub key: String,
    pub value: String,
    pub pos: Option<crate::ast::Pos>,
    pub own: OwnSource,
    pub file: Option<String>,
    /// The node the carrier was on, by slot address, and its tree path (C2-A-173).
    pub site: Option<usize>,
    pub path: Option<String>,
}

pub(crate) use profile::ProfileLoss;

#[derive(Default)]
pub(crate) struct LossDetails {
    pub destinations: Vec<DestinationLoss>,
    pub raws: Vec<RawLoss>,
    pub carriers: Vec<CarrierLoss>,
    pub profiles: Vec<ProfileLoss>,
    /// The includes the render wrote as text.
    pub includes: Vec<Place>,
    /// The expanded includes under `roundtrip` (C2-N-079).
    pub expanded: Vec<Place>,
    /// The extension nodes a tree render wrote through their fallback.
    pub extensions: Vec<ExtensionLoss>,
    /// C2-H-208: the first heading a shift raised above 6, as a position and a file.
    pub shift: Option<(Option<crate::ast::Pos>, Option<String>)>,
    /// C2-H-201: the first node past the derived-text budget.
    pub derived: Option<DerivedLoss>,
}

/// C2-H-201: where the derived text of a render first did not fit, and the budget it had.
#[derive(Clone, Debug)]
pub(crate) struct DerivedLoss {
    pub pos: Option<crate::ast::Pos>,
    pub file: Option<String>,
    pub budget: usize,
}

impl LossDetails {
    fn extend(&mut self, renderer: &mut Renderer<'_, '_>) {
        self.destinations.append(&mut renderer.destination_losses);
        self.raws.append(&mut renderer.raw_losses);
        self.carriers.append(&mut renderer.carrier_losses);
        self.profiles.append(&mut renderer.profile_losses);
        self.includes.append(&mut renderer.include_losses);
        if self.shift.is_none() {
            self.shift = renderer.shift_loss.take();
        }
        if self.derived.is_none() {
            self.derived = renderer.derived_loss.take();
        }
    }
}

/// C2-H-201: the derived-text budget of a render of `doc`.
fn derived_budget(doc: &Document<'_>) -> usize {
    crate::tables::DERIVED_TEXT_BYTES.max(
        usize::try_from(doc.src_byte_length.unwrap_or(0))
            .unwrap_or(0)
            .saturating_mul(crate::tables::DERIVED_TEXT_FACTOR),
    )
}

/// About the output length: twice the source length the tree covers.
fn out_estimate(doc: &Document<'_>) -> usize {
    // A decoded tree's positions are not checked against its source: the hint stays bounded.
    const MAX_ESTIMATE: usize = 1 << 24;
    let end = doc
        .children
        .last()
        .and_then(Node::pos)
        .map_or(0, crate::ast::Pos::end);
    2 * end.min(MAX_ESTIMATE)
}

/// The state of one render.
pub(crate) struct Renderer<'r, 'a> {
    opts: &'r RenderOptions,
    speller: &'r dyn CanonicalSpeller,
    doc: &'r Document<'a>,
    src: Option<SourceView<'r>>,
    /// The files of an expanded tree: an included node reads no top-level source.
    files: Option<&'r crate::resolve::files::Files<'a>>,
    out: String,
    order: Order<'r, 'a>,
    /// The anchor id of each note mark (C2-H-088).
    mark_ids: AddrMap<usize, String>,
    /// The extensions with an expanded include below a named slot, read once a hook asks.
    slot_includes: std::cell::OnceCell<crate::hash::AddrSet<usize>>,
    /// The anchor id of each note, in number order (C2-H-202).
    note_ids: Vec<String>,
    shared_notes: Option<ext_output::SharedNotes>,
    links: HashMap<&'a str, &'r LinkReferenceDefinition<'a>>,
    abbreviation_definitions: HashMap<&'a str, &'a str>,
    hidden_heading_ids: HashSet<&'a str>,
    /// The headings that the profile degraded before the render of a diff fragment.
    view_headings: Option<std::rc::Rc<HashSet<String>>>,
    xref_text: HashMap<String, String>,
    xref_forms: HashMap<String, (String, String)>,
    derived: DerivedBudget,
    /// The budget the render started with, for the `derived-text-budget` message.
    derived_budget: usize,
    /// Set once `derived-text-budget` is in `losses`.
    derived_loss: Option<DerivedLoss>,
    adm_ids: AddrMap<usize, String>,
    /// The ids that a note, a mark or a titled block would have, had nothing else taken them.
    displaced_ids: Vec<String>,
    /// The top-level `footnotes` directive that places the section (C2-H-093).
    placing: Option<usize>,
    /// Note marks met inside link text, written after the outermost link.
    pending: String,
    in_link: usize,
    /// C2-H-215: `None` when the render holds no snippet carriers (no
    /// `roundtrip` or no expanded use); else the innermost use whose copy holds the open link.
    snippets: Option<Option<usize>>,
    /// The use around the extension a returned slot belongs to, for the note marks in the slot.
    slot_mark: Option<usize>,
    in_abbr: usize,
    /// Writing a line of a line block; `true` while its leading text is next (C2-H-043).
    verse: Option<bool>,
    /// List, quote, and div levels for C2-H-166.
    profile_depth: usize,
    caption_inner: Option<usize>,
    /// The table inside the figure a renderer writes, which carries its caption and identity.
    bare_table: Option<usize>,
    /// The `longDescription` blocks met in the block being written (C2-H-080).
    long_desc: Vec<&'r [Node<'a>]>,
    /// The notes the section writes.
    shown: Vec<bool>,
    /// A line was written (an empty first line still counts, C2-H-134).
    started: bool,
    /// Inside a node that stays while its children are degraded.
    degrading: usize,
    losses: Vec<&'static str>,
    extension_losses: Vec<ExtensionLoss>,
    destination_losses: Vec<DestinationLoss>,
    raw_losses: Vec<RawLoss>,
    include_losses: Vec<Place>,
    carrier_losses: Vec<CarrierLoss>,
    spelling_losses: Vec<(usize, SpellingLoss)>,
    returned_losses: Vec<(usize, String)>,
    profile_losses: Vec<ProfileLoss>,
    shift_loss: Option<(Option<crate::ast::Pos>, Option<String>)>,
    /// Comments of comment-only lines and the break each takes (C2-H-069).
    hidden: AddrSet<usize>,
    /// The row of `opts.profile` in the profile table.
    profile: Option<&'static crate::tables::ProfileRow>,
    hook: Option<&'r dyn ExtensionHook>,
    /// The arena of `doc`, which names the file of a position for host callbacks.
    arena: Option<&'r crate::Arena>,
    /// The include file of the extension whose fallback is being rendered;
    /// the files map does not index a fallback it expected unused.
    fallback_file: Option<&'r str>,
    shift_override: Option<crate::heading_shift::Found>,
    /// The block depth of a nested body: no sections, every line at it.
    body_depth: Option<usize>,
    /// What the open blocks still have to write, the innermost last.
    steps: Vec<block::Step<'r, 'a>>,
    /// The tables that are open, the innermost last.
    tables: Vec<table::Open<'r, 'a>>,
    /// The extensions whose output is open, the innermost last, and the state around each open slot.
    outputs: Vec<block::OpenOutput<'r, 'a>>,
    around: Vec<block::Around<'r, 'a>>,
    /// Reused between leaves, empty outside an inline walk.
    inline_steps: Vec<inline::Step<'r, 'a>>,
}

/// The escaped link text of each resolved cross-reference target, with the title and full forms
/// `xrefDisplay` selects (C2-H-096).
#[derive(Clone, Copy)]
struct XrefLabels<'x> {
    texts: &'x HashMap<String, String>,
    forms: Option<&'x HashMap<String, (String, String)>>,
    /// C2-H-201: the budget a written degraded label draws on; `None` where the text is only measured.
    budget: Option<&'x DerivedBudget>,
    /// The included files, which name the file of a label past the budget.
    files: Option<&'x crate::resolve::files::Files<'x>>,
}

impl<'x> XrefLabels<'x> {
    fn escaped(self, target: &str, display: Option<XrefDisplay>) -> Option<&'x str> {
        if let Some((title, full)) = self.forms.and_then(|forms| forms.get(target)) {
            match display {
                Some(XrefDisplay::Title) => return Some(title),
                Some(XrefDisplay::Full) => return Some(full),
                _ => {}
            }
        }
        self.texts.get(target).map(String::as_str)
    }
}

impl crate::resolve::plain::XrefText for XrefLabels<'_> {
    fn resolved_text(&self, n: &Node, x: &crate::ast::Xref, href: &str, out: &mut String) {
        let target = href.strip_prefix('#').unwrap_or(href);
        if let Some(text) = self.escaped(target, x.display) {
            let file_of = |pos: Option<&crate::ast::Pos>| {
                let files = self.files?;
                files.file_of_pos(pos?).map(str::to_string)
            };
            if self
                .budget
                .is_some_and(|budget| !budget.charge(text.len(), n, file_of))
            {
                out.push_str(x.key);
            } else {
                esc::unescape_text(text, out);
            }
        }
    }
}

impl<'r, 'a> Renderer<'r, 'a> {
    fn xref_label_text(&self, target: &str, display: Option<XrefDisplay>) -> Option<&str> {
        self.xref_labels().escaped(target, display)
    }

    fn xref_labels(&self) -> XrefLabels<'_> {
        XrefLabels {
            texts: &self.xref_text,
            forms: self.opts.xref_display.then_some(&self.xref_forms),
            budget: None,
            files: None,
        }
    }

    fn new(
        doc: &'r Document<'a>,
        opts: &'r RenderOptions,
        speller: &'r dyn CanonicalSpeller,
    ) -> Self {
        Self::with_order(doc, opts, true, speller)
    }

    fn with_order(
        doc: &'r Document<'a>,
        opts: &'r RenderOptions,
        ordered: bool,
        speller: &'r dyn CanonicalSpeller,
    ) -> Self {
        Self::build(doc, opts, ordered, None, speller)
    }

    fn build(
        doc: &'r Document<'a>,
        opts: &'r RenderOptions,
        ordered: bool,
        files: Option<&'r crate::resolve::files::Files<'a>>,
        speller: &'r dyn CanonicalSpeller,
    ) -> Self {
        let (profile, hides_headings) = profile::active(opts);
        let _profile = crate::resolve::view::profile_scope(opts.profile);
        let _view = (ordered || hides_headings).then(crate::resolve::view::scope);
        let order = if ordered || hides_headings {
            Order::build_with(doc, files)
        } else {
            Order::default()
        };
        let hidden_heading_ids = if hides_headings {
            order
                .visits
                .iter()
                .filter_map(|v| heading_id(v.node))
                .collect()
        } else {
            HashSet::new()
        };
        let mut abbreviation_definitions = HashMap::new();
        for node in doc.children.iter() {
            if let Node::AbbreviationDef(def) = node {
                abbreviation_definitions
                    .entry(def.key)
                    .or_insert(def.expansion);
            }
        }
        let mut r = Self::initial(doc, opts, files, speller);
        r.profile = profile;
        r.order = order;
        r.abbreviation_definitions = abbreviation_definitions;
        r.hidden_heading_ids = hidden_heading_ids;
        r.inherit_budget();
        r.index();
        r
    }

    fn initial(
        doc: &'r Document<'a>,
        opts: &'r RenderOptions,
        files: Option<&'r crate::resolve::files::Files<'a>>,
        speller: &'r dyn CanonicalSpeller,
    ) -> Self {
        let derived_budget = derived_budget(doc);
        Self {
            opts,
            speller,
            doc,
            src: None,
            files,
            out: String::with_capacity(out_estimate(doc)),
            order: Order::default(),
            mark_ids: AddrMap::default(),
            slot_includes: std::cell::OnceCell::new(),
            note_ids: Vec::new(),
            shared_notes: None,
            links: HashMap::new(),
            abbreviation_definitions: HashMap::new(),
            hidden_heading_ids: HashSet::new(),
            view_headings: crate::resolve::fragment::profiled(),
            xref_text: HashMap::new(),
            xref_forms: HashMap::new(),
            derived: DerivedBudget::new(derived_budget),
            derived_budget,
            derived_loss: None,
            adm_ids: AddrMap::default(),
            displaced_ids: Vec::new(),
            placing: None,
            pending: String::new(),
            in_link: 0,
            snippets: None,
            slot_mark: None,
            in_abbr: 0,
            verse: None,
            profile_depth: 0,
            caption_inner: None,
            bare_table: None,
            long_desc: Vec::new(),
            shown: Vec::new(),
            started: false,
            degrading: 0,
            losses: Vec::new(),
            extension_losses: Vec::new(),
            destination_losses: Vec::new(),
            raw_losses: Vec::new(),
            include_losses: Vec::new(),
            carrier_losses: Vec::new(),
            spelling_losses: Vec::new(),
            returned_losses: Vec::new(),
            profile_losses: Vec::new(),
            shift_loss: None,
            hidden: AddrSet::default(),
            profile: None,
            hook: None,
            arena: None,
            fallback_file: None,
            shift_override: None,
            body_depth: None,
            steps: Vec::new(),
            tables: Vec::new(),
            outputs: Vec::new(),
            around: Vec::new(),
            inline_steps: Vec::new(),
        }
    }

    fn inherit_budget(&mut self) {
        // C2-N-094: the snippet copies drew on the budget first; the renderer goes on from what they left.
        if let Some(b) = crate::snippet::expand::with_side(|side| side.and_then(|s| s.budget)) {
            self.derived.remaining.set(b.left);
            self.derived.exhausted.set(b.reported);
            self.derived_budget = b.bytes;
            self.snippets = self.opts.roundtrip.then_some(None);
        } else if let Some(lowered) = crate::snippet::expand::test_derived_bytes() {
            self.derived.remaining.set(lowered);
            self.derived_budget = lowered;
        }
    }

    /// C2-X-050: `Some(true)` when a host renderer wrote the node, `Some(false)`
    /// when it failed, which is reported, and the fallback follows.
    fn hooked(
        &mut self,
        n: &'r Node<'a>,
        block: bool,
        out: Option<&mut String>,
        depth: usize,
    ) -> Option<bool> {
        let hook = self.hook?;
        let enclosing = self.share_enclosing(hook, n);
        let addr = crate::resolve::order::addr(n);
        let captioned = self.caption_inner == Some(addr);
        let slot_includes = self.slot_includes.get_or_init(|| {
            let mut out = crate::hash::AddrSet::default();
            crate::include::in_slots(&*self.doc.children, &mut out);
            out
        });
        let origin = NodeOrigin {
            slot_include: slot_includes.contains(&addr)
                && !self.files.is_some_and(|files| files.placed.contains(&addr)),
            ..self.origin()
        };
        let Ok(hooked) = hook.render_node(n, &origin, block, depth, captioned)? else {
            self.extension_loss(extension_loss::FAILED, n);
            self.fallback_attributes(n);
            return Some(false);
        };
        match out {
            Some(out) => self.hooked_into(n, &hooked, out),
            None => self.hooked_block(n, hooked, enclosing, depth),
        }
        Some(true)
    }

    /// The source of the file `n` stands in, when the renderer holds it.
    fn src_of(&self, n: &Node<'_>) -> Option<SourceView<'r>> {
        self.src
            .filter(|_| !self.files.is_some_and(|f| f.included(n)))
    }

    /// What names the files of the positions host callbacks receive.
    const fn origin(&self) -> NodeOrigin<'_, 'a> {
        NodeOrigin {
            arena: self.arena,
            files: self.files,
            enclosing: self.fallback_file,
            mark_ids: Some(&self.mark_ids),
            slot_include: false,
        }
    }

    /// Runs `render` with `n`'s include file as the file of the fallback
    /// nodes it writes.
    fn in_fallback_of(&mut self, n: &Node<'_>, render: impl FnOnce(&mut Self)) {
        let saved = self.fallback_file;
        self.enter_fallback(n);
        render(self);
        self.fallback_file = saved;
    }

    fn enter_fallback(&mut self, n: &Node<'_>) {
        if let Some(file) = self
            .files
            .and_then(|files| n.pos().and_then(|pos| files.file_of_pos(pos)))
        {
            self.fallback_file = Some(file);
        }
    }

    /// C2-N-063, C2-N-070: an include written as text, with its place.
    fn report_include(&mut self, include: &crate::ast::Include<'_>) {
        self.losses.push("include-unresolved");
        self.include_losses.push(Place {
            file: self.file_of(include.pos.as_ref()),
            path: include.path.to_string(),
            pos: include.pos,
        });
    }

    fn file_of(&self, pos: Option<&crate::ast::Pos>) -> Option<String> {
        file_name(self.files, self.arena, pos)
    }

    /// C2-H-208: the first heading of the view a shift raised above 6.
    fn report_shift(&mut self) {
        if self.opts.heading_shift == 0 {
            return;
        }
        let files = self.files;
        let file_of = |pos: &crate::ast::Pos| files?.file_of_pos(pos).map(str::to_string);
        let shifted = self
            .shift_override
            .clone()
            .unwrap_or_else(|| crate::heading_shift::first_above_6(self.doc.children, &file_of));
        if let Some(found) = shifted {
            self.losses.push(crate::heading_shift::ABOVE_6);
            self.shift_loss = Some(found);
        }
    }

    fn hidden_heading(&self, href: &str) -> bool {
        href.strip_prefix('#')
            .is_some_and(|id| {
                self.hidden_heading_ids.contains(id)
                    || self.view_headings.as_ref().is_some_and(|ids| ids.contains(id))
            })
    }

    /// The definition in the reference's file, then its outward include chain.
    fn link_definition(
        &self,
        node: &Node<'a>,
        key: &str,
    ) -> Option<crate::resolve::files::LinkDefinition<'a>> {
        if let Some(files) = self.files {
            return files.link_definition(node, key);
        }
        self.links
            .get(key)
            .map(|d| crate::resolve::files::LinkDefinition::new(d, None))
    }

    fn filter(&self) -> Filter<'r> {
        Filter {
            policy: Some(&self.opts.url_policy),
            id_prefix: &self.opts.id_prefix,
        }
    }

    /// Appends one line at `depth` (C2-H-005).
    fn line(&mut self, depth: usize, s: &str) {
        if self.started {
            self.out.push('\n');
        }
        self.started = true;
        for _ in 0..depth {
            self.out.push_str("  ");
        }
        self.out.push_str(s);
    }

    /// One line at `depth` that `f` writes into the output; left out when
    /// `f` returns false.
    fn line_with(&mut self, depth: usize, f: impl FnOnce(&mut Self, &mut String) -> bool) {
        let mut out = std::mem::take(&mut self.out);
        let (mark, was) = (out.len(), self.started);
        if self.started {
            out.push('\n');
        }
        self.started = true;
        for _ in 0..depth {
            out.push_str("  ");
        }
        if !f(self, &mut out) {
            out.truncate(mark);
            self.started = was;
        }
        self.out = out;
    }

    /// The empty line of an empty container body (C2-H-008).
    fn blank(&mut self) {
        self.out.push('\n');
    }
}

/// The id a heading carries: authored, else generated.
pub(crate) fn heading_id<'a>(n: &Node<'a>) -> Option<&'a str> {
    let Node::Heading(h) = n else { return None };
    h.attrs.as_ref().and_then(|a| a.id).or(h.generated_id)
}

/// An authored `aria-label` or `aria-labelledby` (C2-H-155).
fn authored_name(a: Option<&crate::ast::Attrs>) -> bool {
    a.is_some_and(|a| {
        a.key_values.iter().any(|(k, _)| {
            k.eq_ignore_ascii_case("aria-label") || k.eq_ignore_ascii_case("aria-labelledby")
        })
    })
}
