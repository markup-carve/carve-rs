//! The HTML renderer (C2-H): a resolved tree to an HTML fragment.

mod abbreviation;
mod fragments;
pub(crate) use fragments::{IndependentFragments, render_block_fragments};
pub mod attrs;
mod block;
mod code_block_callback;
mod host_node;
pub(crate) use host_node::NodeOrigin;
mod derived;
pub mod esc;
pub(crate) mod ext_output;
pub(crate) use ext_output::{ExtensionHook, Hooked};
mod inline;
mod notes;
pub(crate) mod profile;
mod table;
mod task;
pub(crate) use table::percent;
pub mod url;
pub(crate) use inline::CORE_SEMANTIC_KEYS;
pub(crate) use inline::bare_or_quoted;

use crate::ast::{Document, LinkReferenceDefinition, Node, XrefDisplay};
use crate::hash::{AddrMap, AddrSet};
use crate::options::RenderOptions;
use crate::render_service::CanonicalSpeller;
use crate::resolve::order::{Order, addr, caption_of, is_panel, mark_of};
use crate::resolve::{label_key, plain, slug};
use crate::source::SourceView;
use attrs::{El, Filter};
use derived::DerivedBudget;
use std::collections::hash_map::Entry;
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

/// [`render_with_details`] of a supplied tree, with the files of its
/// expanded includes and a host's extension renderers where there are any.
/// The HTML of a tree render, its losses and the records that name what each loss is about.
pub(crate) struct TreeParts {
    pub html: String,
    pub losses: Vec<&'static str>,
    pub derived: Option<usize>,
    /// The budget the render had when `derived` did not fit (C2-H-201).
    pub derived_budget: Option<usize>,
    pub extension_nodes: Vec<(usize, String)>,
    pub destinations: Vec<DestinationLoss>,
    pub profiles: Vec<ProfileLoss>,
    pub raws: Vec<RawLoss>,
    pub carriers: Vec<CarrierLoss>,
}

pub(crate) fn render_tree_parts<'a>(
    doc: &Document<'a>,
    arena: &crate::Arena,
    opts: &RenderOptions,
    files: Option<&crate::resolve::files::Files<'a>>,
    hook: Option<&dyn ExtensionHook>,
    shift_override: Option<crate::heading_shift::Found>,
    source: Option<&str>,
) -> TreeParts {
    render_body_parts(doc, arena, opts, files, hook, shift_override, None, source)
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
        let enclosing = hook.enclosing_note_ids();
        if !enclosing.is_empty() {
            r.note_ids = enclosing;
        }
    }
    r.arena = Some(arena);
    if opts.smart_typography && hook.is_some_and(|h| h.quotes().is_some()) {
        r.xref_text.clear();
        r.targets();
    }
    r.shift_override = shift_override;
    r.body_depth = body_depth;
    r.document();
    TreeParts {
        html: r.out,
        losses: r.losses,
        derived: r.derived.failure(),
        derived_budget: r.derived_loss.map(|d| d.budget),
        extension_nodes: r.extension_loss_nodes,
        destinations: r.destination_losses,
        profiles: r.profile_losses,
        raws: r.raw_losses,
        carriers: r.carrier_losses,
    }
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
    if let Some(details) = details {
        details.extend(&mut r);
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

pub(crate) struct DestinationLoss {
    pub image: bool,
    pub attribute: bool,
    pub pos: Option<crate::ast::Pos>,
    pub value: String,
    pub file: Option<String>,
    pub site: Option<(usize, String)>,
    /// The tree path of `site` (C2-A-173), set once the render is done.
    pub path: Option<String>,
}

pub(crate) struct RawLoss {
    pub kind: &'static str,
    pub format: String,
    pub pos: Option<crate::ast::Pos>,
    pub file: Option<String>,
}

pub(crate) struct CarrierLoss {
    pub key: String,
    pub pos: Option<crate::ast::Pos>,
    pub regions: Vec<(u32, u32)>,
    pub file: Option<String>,
    /// The node the carrier was on, by slot address, and its tree path (C2-A-173).
    pub site: Option<usize>,
    pub path: Option<String>,
}

pub(crate) struct ProfileLoss {
    pub pos: Option<crate::ast::Pos>,
    pub construct: &'static str,
    pub nesting: bool,
    pub file: Option<String>,
}

#[derive(Default)]
pub(crate) struct LossDetails {
    pub destinations: Vec<DestinationLoss>,
    pub raws: Vec<RawLoss>,
    pub carriers: Vec<CarrierLoss>,
    pub profiles: Vec<ProfileLoss>,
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
    /// The anchor id of each note, in number order (C2-H-202).
    note_ids: Vec<String>,
    links: HashMap<&'a str, &'r LinkReferenceDefinition<'a>>,
    abbreviation_definitions: HashMap<&'a str, &'a str>,
    hidden_heading_ids: HashSet<&'a str>,
    xref_text: HashMap<String, String>,
    xref_forms: HashMap<String, (String, String)>,
    derived: DerivedBudget,
    /// The budget the render started with, for the `derived-text-budget` message.
    derived_budget: usize,
    /// Set once `derived-text-budget` is in `losses`.
    derived_loss: Option<DerivedLoss>,
    adm_ids: AddrMap<usize, String>,
    /// The top-level `footnotes` directive that places the section (C2-H-093).
    placing: Option<usize>,
    /// Note marks met inside link text, written after the outermost link.
    pending: String,
    in_link: usize,
    /// C2-H-215: `None` when the render holds no snippet carriers (no
    /// `roundtrip` or no expanded use); else the innermost use whose copy holds the open link.
    snippets: Option<Option<usize>>,
    in_abbr: usize,
    /// Writing a line of a line block; `true` while its leading text is next (C2-H-043).
    verse: Option<bool>,
    level: usize,
    /// List, quote, and div levels for C2-H-166, separate from walk depth.
    profile_depth: usize,
    caption_inner: Option<usize>,
    /// The `longDescription` blocks met in the block being written (C2-H-080).
    long_desc: Vec<&'r [Node<'a>]>,
    /// The notes the section writes.
    shown: Vec<bool>,
    /// A line was written (an empty first line still counts, C2-H-134).
    started: bool,
    /// Inside a node that stays while its children are degraded.
    degrading: usize,
    losses: Vec<&'static str>,
    extension_loss_nodes: Vec<(usize, String)>,
    destination_losses: Vec<DestinationLoss>,
    raw_losses: Vec<RawLoss>,
    carrier_losses: Vec<CarrierLoss>,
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
    /// Spare node lists, reused across list items.
    node_lists: Vec<Vec<&'r Node<'a>>>,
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
            if self.budget.is_some_and(|budget| !budget.charge(text.len(), n, file_of)) {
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

    fn new(doc: &'r Document<'a>, opts: &'r RenderOptions, speller: &'r dyn CanonicalSpeller) -> Self {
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
        let profile = crate::tables::PROFILES
            .iter()
            .find(|p| p.name == opts.profile.as_str());
        let hides_headings = profile.is_some_and(|row| {
            row.denied_block.contains(&"heading")
                || row
                    .allowed_block
                    .is_some_and(|allow| !allow.contains(&"heading"))
        });
        // A row that restricts nothing answers every check as no row does.
        let profile = profile.filter(|row| {
            !row.denied_block.is_empty()
                || !row.denied_inline.is_empty()
                || row.allowed_block.is_some()
                || row.allowed_inline.is_some()
                || row.max_nesting.is_some()
        });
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
        let derived_budget = derived_budget(doc);
        let mut r = Renderer {
            opts,
            speller,
            doc,
            src: None,
            files,
            out: String::with_capacity(out_estimate(doc)),
            order,
            mark_ids: AddrMap::default(),
            note_ids: Vec::new(),
            links: HashMap::new(),
            abbreviation_definitions,
            hidden_heading_ids,
            xref_text: HashMap::new(),
            xref_forms: HashMap::new(),
            derived: DerivedBudget::new(derived_budget),
            derived_budget,
            derived_loss: None,
            adm_ids: AddrMap::default(),
            placing: None,
            pending: String::new(),
            in_link: 0,
            snippets: None,
            in_abbr: 0,
            verse: None,
            level: 0,
            profile_depth: 0,
            caption_inner: None,
            long_desc: Vec::new(),
            shown: Vec::new(),
            started: false,
            degrading: 0,
            losses: Vec::new(),
            extension_loss_nodes: Vec::new(),
            destination_losses: Vec::new(),
            raw_losses: Vec::new(),
            carrier_losses: Vec::new(),
            profile_losses: Vec::new(),
            shift_loss: None,
            hidden: AddrSet::default(),
            profile,
            hook: None,
            arena: None,
            fallback_file: None,
            shift_override: None,
            body_depth: None,
            node_lists: Vec::new(),
        };
        // C2-N-094: the snippet copies drew on the budget first; the renderer goes on from what they left.
        if let Some(b) = crate::snippet::expand::with_side(|side| side.and_then(|s| s.budget)) {
            r.derived.remaining.set(b.left);
            r.derived.exhausted.set(b.reported);
            r.derived_budget = b.bytes;
            r.snippets = opts.roundtrip.then_some(None);
        } else if let Some(lowered) = crate::snippet::expand::test_derived_bytes() {
            r.derived.remaining.set(lowered);
            r.derived_budget = lowered;
        }
        r.index();
        r
    }

    /// C2-X-050: `Some(true)` when a host renderer wrote the node, `Some(false)`
    /// when it failed and the fallback follows without its own loss.
    fn hooked(
        &mut self,
        n: &Node<'_>,
        block: bool,
        out: Option<&mut String>,
        depth: usize,
    ) -> Option<bool> {
        let hook = self.hook?;
        let _notes = (!self.note_ids.is_empty())
            .then(|| ext_output::EnclosingNotes::new(hook, &self.note_ids));
        let captioned = self.caption_inner == Some(crate::resolve::order::addr(n));
        let rendered = match hook.render_node(n, &self.origin(), &self.mark_ids, block, depth, captioned) {
            Some(rendered) => rendered?,
            None => hook.render(&serde_json::to_value(n).ok()?, None, block, depth, captioned)?,
        };
        let Ok(hooked) = rendered else {
            return Some(false);
        };
        let html = self.hooked_html(n, &hooked);
        match out {
            Some(out) => out.push_str(&html),
            None => self.line(depth, &html),
        }
        Some(true)
    }

    /// The source of the file `n` stands in, when the renderer holds it.
    fn src_of(&self, n: &Node<'_>) -> Option<SourceView<'r>> {
        self.src
            .filter(|_| !self.files.is_some_and(|f| f.included(n)))
    }

    /// What names the files of the positions host callbacks receive.
    const fn origin(&self) -> NodeOrigin<'r, 'a> {
        NodeOrigin {
            arena: self.arena,
            files: self.files,
            enclosing: self.fallback_file,
        }
    }

    /// Runs `render` with `n`'s include file as the file of the fallback
    /// nodes it writes.
    fn in_fallback_of(&mut self, n: &Node<'_>, render: impl FnOnce(&mut Self)) {
        let saved = self.fallback_file;
        if let Some(file) = self
            .files
            .and_then(|files| n.pos().and_then(|pos| files.file_of_pos(pos)))
        {
            self.fallback_file = Some(file);
        }
        render(self);
        self.fallback_file = saved;
    }

    fn file_of(&self, pos: Option<&crate::ast::Pos>) -> Option<String> {
        self.files
            .and_then(|files| pos.and_then(|pos| files.file_of_pos(pos)))
            .map(str::to_string)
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
            .is_some_and(|id| self.hidden_heading_ids.contains(id))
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
            .map(|d| crate::resolve::files::LinkDefinition {
                href: d.href,
                tooltip: d.tooltip,
                attrs: d.attrs,
                lang: d.lang,
            })
    }

    /// C2-H-215: the carriers of the expanded snippet use `n` stands for, under `roundtrip`.
    #[inline]
    fn snippet_tail(&self, n: &Node<'_>) -> Option<String> {
        self.snippets?;
        Self::snippet_tail_at(n.payload_addr())
    }

    /// [`Self::snippet_tail`] of a node's own struct.
    #[inline]
    fn snippet_tail_of<T>(&self, payload: &T) -> Option<String> {
        self.snippets?;
        Self::snippet_tail_at(std::ptr::from_ref(payload).addr())
    }

    /// C2-H-215: the `N` of the innermost expanded use around a copied note reference or link.
    fn snippet_mark(&self, n: &Node<'_>) -> Option<usize> {
        self.snippets?;
        crate::snippet::expand::with_side(|side| side?.marks.get(&n.payload_addr()).copied())
    }

    fn snippet_tail_at(addr: usize) -> Option<String> {
        crate::snippet::expand::with_side(|side| {
            let c = side?.carriers.get(&addr)?;
            let mode = if c.block { "block" } else { "inline" };
            let scope = if c.include {
                " data-carve-snippet-scope=\"include\""
            } else {
                ""
            };
            Some(format!(
                " data-carve-snippet=\"{}:{mode}:${}\"{scope}",
                c.n, c.name
            ))
        })
    }

    fn filter(&self) -> Filter<'r> {
        Filter {
            policy: Some(&self.opts.url_policy),
            id_prefix: &self.opts.id_prefix,
        }
    }

    fn index(&mut self) {
        let doc = self.doc;
        for c in doc.children.iter() {
            if let Node::LinkReferenceDefinition(d) = c {
                self.links.entry(d.key).or_insert(d);
            }
        }
        // Gap HTML-015: a note whose marks the profile degrades is not written.
        self.shown = self
            .order
            .notes
            .iter()
            .map(|n| {
                self.profile_allows_type(
                    if matches!(n.node, Node::Footnote(_)) {
                        "footnote_ref"
                    } else {
                        "inline_footnote"
                    },
                    false,
                )
            })
            .collect();
        self.placing = if self.shown.contains(&true) {
            doc.children.iter().find(|c| matches!(c, Node::Directive(d) if d.kind == crate::ast::DirectiveKind::Footnotes)).map(addr)
        } else {
            None
        };
        self.targets();
        self.generated_ids();
    }

    /// The text of each cross-reference target (C2-H-096).
    fn targets(&mut self) {
        if !self
            .order
            .visits
            .iter()
            .any(|v| matches!(v.node, Node::Xref(_)))
        {
            return;
        }
        let quotes = self
            .opts
            .smart_typography
            .then(|| self.hook.and_then(|h| h.quotes()))
            .flatten();
        for (id, text, title) in
            target_texts(&self.order, self.opts, quotes, self.opts.smart_typography)
        {
            self.add_target(id, &text, title);
        }
        // A diff fragment's own targets come first, as a transform may have changed them.
        if let Some(facts) = crate::resolve::fragment::current() {
            self.fragment_targets(&facts);
        }
    }

    /// C2-H-219: a diff fragment reads the targets its cross-references name from its whole tree.
    fn fragment_targets(&mut self, facts: &crate::resolve::fragment::Facts) {
        let ids: Vec<String> = self
            .order
            .visits
            .iter()
            .filter_map(|v| match v.node {
                Node::Xref(x) => x.href.map(|href| href.strip_prefix('#').unwrap_or(href).to_string()),
                _ => None,
            })
            .collect();
        for id in ids {
            if let Some((text, title)) = facts.target_text(&id) {
                self.add_target(id, text, title.clone());
            }
        }
    }

    fn add_target(&mut self, id: String, text: &str, title: Option<String>) {
        if self.opts.xref_display {
            if let Entry::Vacant(slot) = self.xref_text.entry(id.clone()) {
                if let Some(title) = title {
                    let full = if title.is_empty() {
                        text.to_string()
                    } else {
                        format!("{text}: {title}")
                    };
                    self.xref_forms
                        .insert(id, (esc::text_str(&title), esc::text_str(&full)));
                }
                slot.insert(esc::text_str(text));
            }
        } else {
            self.xref_text
                .entry(id)
                .or_insert_with(|| esc::text_str(text));
        }
    }

    /// C2-H-156: `adm-N` for titled admonitions and the titled placing
    /// directive, after every authored id and generated heading id.
    fn generated_ids(&mut self) {
        if self.order.notes.is_empty()
            && !self.order.visits.iter().any(|visit| {
                matches!(visit.node, Node::Admonition(a) if a.title.is_some())
                    || matches!(visit.node, Node::Directive(d) if d.title.is_some())
            })
        {
            return;
        }
        let mut taken = slug::Taken::default();
        reserve_ids(self.doc.children, &mut taken, 0);
        let collisions = !taken.is_empty();
        self.admonition_ids(&mut taken, collisions);
        self.note_ids(&mut taken, collisions);
    }

    fn admonition_ids(&mut self, taken: &mut slug::Taken, collisions: bool) {
        let placing = self.placing;
        let titled = |v: &crate::resolve::order::Visit<'_, '_>| match v.node {
            Node::Admonition(a) => a.title.is_some() && !authored_name(a.attrs),
            Node::Directive(d) => d.title.is_some() && placing == Some(addr(v.node)),
            _ => false,
        };
        if !self.order.visits.iter().any(titled) {
            return;
        }
        let mut n = 0usize;
        for v in &self.order.visits {
            if titled(v) {
                n += 1;
                let id = allocated_id(taken, format!("adm-{n}"), collisions);
                self.adm_ids.insert(addr(v.node), id);
            }
        }
    }

    fn note_ids(&mut self, taken: &mut slug::Taken, collisions: bool) {
        self.note_ids = vec![String::new(); self.order.notes.len()];
        let mut counts = vec![0usize; self.order.notes.len()];
        for visit in &self.order.visits {
            let Some(num) = self.order.number.get(&addr(visit.node)).copied() else {
                continue;
            };
            let Some(count) = counts.get_mut(num.saturating_sub(1)) else {
                continue;
            };
            if *count == 0
                && let Some(slot) = self.note_ids.get_mut(num - 1)
            {
                *slot = allocated_id(taken, format!("fn{num}"), collisions);
            }
            *count += 1;
            let base = if *count == 1 {
                format!("fnref{num}")
            } else {
                format!("fnref{num}-{count}")
            };
            let id = visit
                .node
                .attrs()
                .and_then(|a| a.id)
                .map_or_else(|| allocated_id(taken, base, collisions), str::to_string);
            self.mark_ids.insert(addr(visit.node), id);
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

    fn document(&mut self) {
        self.document_with(true);
    }

    /// `key_values` false skips the reserved carrier walk: no node holds a key-value attribute.
    fn document_with(&mut self, key_values: bool) {
        let doc = self.doc;
        self.report_shift();
        if key_values {
            let mut walk = Reserved {
                losses: &mut self.losses,
                destinations: &mut self.destination_losses,
                carriers: &mut self.carrier_losses,
                policy: &self.opts.url_policy,
                files: self.files,
            };
            for node in doc.children.iter() {
                walk.node(node, 1);
            }
        }
        let depth = self.body_depth.unwrap_or(0);
        if self.opts.sections && self.body_depth.is_none() {
            self.sectioned(doc.children);
        } else {
            let mut i = 0;
            while let Some(c) = doc.children.get(i) {
                if self.opts.roundtrip && matches!(c, Node::AbbreviationDef(_)) {
                    i += self.abbreviation_run(doc.children.get(i..).unwrap_or(&[]), depth);
                } else if self.opts.roundtrip && matches!(c, Node::SnippetDefinition(_)) {
                    i += self.snippet_run(doc.children.get(i..).unwrap_or(&[]), depth);
                } else {
                    self.block(c, depth);
                    i += 1;
                }
            }
        }
        if self.placing.is_none() && self.shown.contains(&true) {
            self.footnote_section(depth, None);
        }
    }

    /// C2-H-026 to C2-H-028: each top-level heading opens a section.
    fn sectioned(&mut self, children: &'r [Node<'a>]) {
        let mut stack: Vec<i64> = Vec::new();
        let mut i = 0;
        while let Some(c) = children.get(i) {
            if self.opts.roundtrip && matches!(c, Node::AbbreviationDef(_)) {
                i += self.abbreviation_run(children.get(i..).unwrap_or(&[]), stack.len());
                continue;
            }
            if self.opts.roundtrip && matches!(c, Node::SnippetDefinition(_)) {
                i += self.snippet_run(children.get(i..).unwrap_or(&[]), stack.len());
                continue;
            }
            if let Node::Heading(h) = c
                && self.profile_allows(c, true)
            {
                while stack.last().is_some_and(|l| *l >= h.level) {
                    stack.pop();
                    self.line(stack.len(), "</section>");
                }
                let mut el = El {
                    id: heading_id(c).map(std::borrow::Cow::Borrowed),
                    ..El::default()
                };
                self.id_carriers(c, &mut el);
                let f = self.filter();
                self.line_with(stack.len(), |_, out| {
                    out.push_str("<section");
                    el.write_into(f, out);
                    out.push('>');
                    true
                });
                stack.push(h.level);
                self.level += 1;
                self.heading(c, stack.len(), false);
                self.level -= 1;
                i += 1;
                continue;
            }
            self.block(c, stack.len());
            i += 1;
        }
        while stack.pop().is_some() {
            self.line(stack.len(), "</section>");
        }
    }

    /// `data-carve-explicit-id` or `data-carve-generated-id` (C2-H-114).
    fn id_carriers(&self, heading: &Node, el: &mut El<'_>) {
        let Node::Heading(h) = heading else { return };
        if !self.opts.roundtrip {
            return;
        }
        if h.attrs.is_some_and(|a| a.id.is_some()) {
            el.carriers.push(("data-carve-explicit-id", None));
        } else if h.generated_id.is_some() {
            el.carriers.push(("data-carve-generated-id", None));
        }
    }

    /// C2-H-208: the rendered element level minus N, after the id carrier.
    fn source_level(&self, heading: &Node, el: &mut El<'_>) {
        let Node::Heading(h) = heading else { return };
        let shift = i64::from(self.opts.heading_shift);
        if self.opts.roundtrip && shift != 0 {
            el.carriers.push((
                "data-carve-source-level",
                Some((h.level - shift).to_string().into()),
            ));
        }
    }
}

/// The text of each cross-reference target of a resolved document, by id,
/// unescaped (C2-H-095, C2-H-096); the first of an id wins.
pub(crate) fn xref_targets_with_quotes(
    doc: &Document<'_>,
    opts: &RenderOptions,
    quotes: Option<&crate::resolve::plain::QuoteGlyphs>,
    smart: bool,
) -> HashMap<String, String> {
    let order = Order::build(doc);
    let mut texts = HashMap::new();
    for (id, text, _) in target_texts(&order, opts, quotes, smart) {
        texts.entry(id).or_insert(text);
    }
    texts
}

/// The targets of a resolved document in order, before the first-wins rule.
pub(crate) fn document_target_texts(
    doc: &Document<'_>,
    opts: &RenderOptions,
    quotes: Option<&crate::resolve::plain::QuoteGlyphs>,
) -> Vec<(String, String, Option<String>)> {
    target_texts(&Order::build(doc), opts, quotes, opts.smart_typography)
}

/// The targets in document order, before the first-wins rule.
fn target_texts(
    order: &Order<'_, '_>,
    opts: &RenderOptions,
    quotes: Option<&crate::resolve::plain::QuoteGlyphs>,
    smart: bool,
) -> Vec<(String, String, Option<String>)> {
    let mut out = Vec::new();
    for v in &order.visits {
        if let Node::FigureGroup(group) = v.node {
            out.extend(panel_targets(group, opts, quotes, smart));
        }
        let (id, text, title) = match v.node {
            Node::Heading(h) => match heading_id(v.node) {
                Some(id) => (
                    id.to_string(),
                    plain::text_of_with_style(h.children, quotes, smart),
                    None,
                ),
                None => continue,
            },
            n => {
                let Some((Node::CaptionNumber(c), before)) = caption_of(n).and_then(mark_of) else {
                    continue;
                };
                let (Some(num), Some(id)) = (c.n, n.attrs().and_then(|a| a.id)) else {
                    continue;
                };
                let label = label_key(before, Some(&opts.symbols));
                let text = if label.is_empty() {
                    num.to_string()
                } else {
                    format!("{label} {num}")
                };
                let title = opts
                    .xref_display
                    .then(|| caption_of(n).map(|caption| caption_title(caption, quotes, smart)))
                    .flatten();
                (id.to_string(), text, title)
            }
        };
        out.push((id, text, title));
    }
    out
}

fn panel_targets(
    group: &crate::ast::FigureGroup<'_>,
    opts: &RenderOptions,
    quotes: Option<&plain::QuoteGlyphs>,
    smart: bool,
) -> Vec<(String, String, Option<String>)> {
    let Some((Node::CaptionNumber(number), before)) = group.caption.as_deref().and_then(mark_of)
    else {
        return Vec::new();
    };
    let Some(number) = number.n else {
        return Vec::new();
    };
    let label = label_key(before, Some(&opts.symbols));
    group
        .children
        .iter()
        .filter(|node| is_panel(node))
        .enumerate()
        .filter_map(|(index, panel)| {
            let id = panel.attrs().and_then(|attrs| attrs.id)?;
            let letter = panel_letter(index);
            let text = if label.is_empty() {
                format!("{number}{letter}")
            } else {
                format!("{label} {number}{letter}")
            };
            let title = opts.xref_display.then(|| {
                caption_of(panel)
                    .map_or_else(String::new, |caption| caption_title(caption, quotes, smart))
            });
            Some((id.to_string(), text, title))
        })
        .collect()
}

/// C2-H-096: remove the marked number and punctuation behind it, then read all caption blocks.
fn caption_title(caption: &Node<'_>, quotes: Option<&plain::QuoteGlyphs>, smart: bool) -> String {
    let Node::Caption(c) = caption else {
        return String::new();
    };
    let mut parts = Vec::new();
    let mut found_mark = false;
    for block in c.children.iter() {
        let children = match block {
            Node::Paragraph(p) => Some(&*p.children),
            Node::Heading(h) => Some(&*h.children),
            _ => None,
        };
        if !found_mark
            && let Some(children) = children
            && let Some(at) = children
                .iter()
                .position(|n| matches!(n, Node::CaptionNumber(_)))
        {
            found_mark = true;
            let tail = plain::text_of_with_style(
                children.get(at + 1..).unwrap_or_default(),
                quotes,
                smart,
            );
            let trimmed =
                tail.trim_start_matches(|c: char| c.is_whitespace() || ":;,.!?–—-".contains(c));
            if !trimmed.is_empty() {
                parts.push(trimmed.to_string());
            }
        } else {
            caption_block_text(block, quotes, smart, &mut parts);
        }
    }
    parts.join(" ")
}

fn caption_block_text(
    node: &Node<'_>,
    quotes: Option<&plain::QuoteGlyphs>,
    smart: bool,
    parts: &mut Vec<String>,
) {
    match node {
        Node::Paragraph(p) => parts.push(plain::text_of_with_style(p.children, quotes, smart)),
        Node::Heading(h) => parts.push(plain::text_of_with_style(h.children, quotes, smart)),
        _ => {
            if let Some(children) = node.children() {
                for child in children {
                    caption_block_text(child, quotes, smart, parts);
                }
            }
        }
    }
}

fn panel_letter(mut index: usize) -> String {
    let mut letters = Vec::new();
    loop {
        let letter = u8::try_from(index % 26).unwrap_or(0);
        letters.push(char::from(b'a' + letter));
        if index < 26 {
            break;
        }
        index = index / 26 - 1;
    }
    letters.into_iter().rev().collect()
}

/// C2-H-116: each authored reserved carrier is a render loss.
struct Reserved<'w, 'f> {
    losses: &'w mut Vec<&'static str>,
    destinations: &'w mut Vec<DestinationLoss>,
    carriers: &'w mut Vec<CarrierLoss>,
    policy: &'w crate::options::UrlPolicy,
    files: Option<&'w crate::resolve::files::Files<'f>>,
}

impl Reserved<'_, '_> {
    fn node(&mut self, node: &Node<'_>, depth: usize) {
        // A definition renders only through its copies, which report their own losses (C2-N-091).
        if depth > crate::resolve::WALK_CAP || matches!(node, Node::SnippetDefinition(_)) {
            return;
        }
        if let Some(attrs) = node
            .attrs()
            .filter(|_| !matches!(node, Node::AbbreviationDef(_)))
        {
            for (index, (key, value)) in attrs.key_values.iter().enumerate() {
                self.key_value(node, index, key, value);
            }
        }
        node.for_each_child(&mut |child| self.node(child, depth + 1));
    }

    fn file_of(&self, node: &Node<'_>) -> Option<String> {
        self.files
            .and_then(|files| node.pos().and_then(|pos| files.file_of_pos(pos)))
            .map(str::to_string)
    }

    fn key_value(&mut self, node: &Node<'_>, index: usize, key: &str, value: &str) {
        let site = crate::resolve::order::addr(node);
        if attrs::RESERVED
            .iter()
            .any(|name| name.eq_ignore_ascii_case(key))
        {
            self.losses.push("carrier-attribute-dropped");
            self.carriers.push(CarrierLoss {
                key: key.to_string(),
                pos: node.pos().copied(),
                regions: carrier_attribute_regions(node),
                file: self.file_of(node),
                site: Some(site),
                path: None,
            });
        }
        if !url::filter_value_in(key, value, None).is_empty()
            && url::filter_value_in(key, value, Some(self.policy)).is_empty()
        {
            self.losses.push("destination-denied");
            self.destinations.push(DestinationLoss {
                image: false,
                attribute: true,
                pos: node.pos().copied(),
                value: value.to_string(),
                file: self.file_of(node),
                site: Some((site, format!("/attrs/keyValues/{index}/1"))),
                path: None,
            });
        }
    }
}

pub(crate) fn carrier_attribute_regions(node: &Node<'_>) -> Vec<(u32, u32)> {
    let Some(span) = node.pos() else {
        return Vec::new();
    };
    let mut children = Vec::new();
    node.for_each_child(&mut |child| {
        if let Some(pos) = child.pos() {
            children.push(*pos);
        }
    });
    children.sort_by_key(|pos| pos.start_offset);
    let mut regions = Vec::new();
    let mut cursor = span.start_offset;
    for child in children {
        if cursor < child.start_offset {
            regions.push((cursor, child.start_offset));
        }
        cursor = cursor.max(child.end_offset);
    }
    if cursor < span.end_offset {
        regions.push((cursor, span.end_offset));
    }
    regions
}

/// The id a heading carries: authored, else generated.
fn heading_id<'a>(n: &Node<'a>) -> Option<&'a str> {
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

fn reserve_ids(nodes: &[Node], taken: &mut slug::Taken, depth: usize) {
    if depth > crate::resolve::WALK_CAP {
        return;
    }
    for n in nodes {
        // An include writes no element of its own, so its id takes no name.
        if let Some(id) = n.attrs().and_then(|a| a.id)
            && !matches!(n, Node::Include(_))
            && (id.starts_with("fn") || id.starts_with("adm-"))
        {
            taken.reserve(id);
        }
        if let Node::Heading(h) = n
            && let Some(id) = &h.generated_id
            && (id.starts_with("fn") || id.starts_with("adm-"))
        {
            taken.reserve(id);
        }
        for c in crate::resolve::order::slots(n) {
            reserve_ids(std::slice::from_ref(c), taken, depth + 1);
        }
        if matches!(n, Node::BlockExtension(_) | Node::InlineExtension(_)) {
            for slot in crate::resolve::view::rendered_slots(n) {
                reserve_ids(slot.nodes, taken, depth + 1);
            }
        }
    }
}

fn allocated_id(taken: &mut slug::Taken, base: String, collisions: bool) -> String {
    if collisions {
        taken.unique(&base)
    } else {
        base
    }
}
