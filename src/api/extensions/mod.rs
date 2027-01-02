//! Host matchers (C2-X-005 to C2-X-031) and the standard
//! extensions built on them, ported from the carve-js reference. A factory
//! returns a [`Bundle`]; [`super::Carve::register`] adds it to a host, and
//! [`super::Carve::enable_standard`] selects one by qualified name with its
//! default options, which is also how the JSON boundary selects them.
//!
//! ```
//! use carve::api::{Carve, RenderOptions, extensions};
//!
//! let mut carve = Carve::new();
//! carve.register(extensions::mermaid(extensions::PresetOptions::default()))?;
//! let html = carve.render("```mermaid\ngraph TD; A-->B\n```", &RenderOptions::default())?;
//! assert_eq!(html, r#"<pre class="mermaid" role="img" aria-label="mermaid">graph TD; A-->B</pre>"#);
//! # Ok::<(), carve::api::Error>(())
//! ```

mod apparatus;
mod callouts;
mod citations;
mod claim;
mod claim_chain;
mod code_group;
mod color_swatch;
mod core_fallback;
mod declarations;
mod details;
mod fenced;
mod glossary;
mod index_cost;
mod index_headings;
mod index_terms;
mod inline_claims;
mod list_table;
mod math;
mod navigation;
mod semantic_span;
mod smart_quotes;
mod svg_sanitize;
mod table_chart;
mod tabs_mode;
mod transforms;
mod wikilinks;

pub use callouts::{CodeCalloutsOptions, code_callouts};
pub use citations::{CitationMode, CitationsOptions, CslItem, citations};
pub(crate) use claim::ClaimerSlot;
pub use claim::{Claim, ClaimSource, Claimed, Claimer, Matcher};
pub(crate) use claim::{Engine, TypedEngine};
pub use code_group::{
    CodeGroupMode, CodeGroupOptions, HighlightFn, HighlightRequest, Highlighter, code_group,
};
pub use color_swatch::{ColorSwatchOptions, SwatchPosition, SwatchShape, color_swatch};
pub use details::{DetailsOptions, SpoilerOptions, details, spoiler};
pub use fenced::{
    ContentMode, DiagramBuilder, DiagramFn, DiagramRequest, FencedRenderOptions, PresetBuilders,
    PresetOptions, Tag, abc, chart, d2, fenced_render, graphviz, mermaid, plantuml, presets,
    vega_lite, wavedrom,
};
pub use glossary::{GlossaryOptions, glossary};
pub use index_terms::{IndexOptions, index};
pub(crate) use inline_claims::InlineClaims;
pub(crate) use list_table::list_table_count;
pub use list_table::{ListTableOptions, list_table};
pub use math::{MathBlockOptions, MathBuilder, MathFn, MathRequest, math_block};
pub use navigation::{
    AutolinkOptions, CrossrefStyle, ExternalLinksOptions, HeadingNumbersOptions,
    HeadingPermalinksOptions, HeadingReferenceOptions, LinkPolicyOptions, ListType, Position,
    TableOfContentsOptions, TocPlacementOptions, autolink, external_links, heading_numbers,
    heading_permalinks, heading_reference, link_policy, table_of_contents, toc_placement,
};
pub use semantic_span::{SEMANTIC_SPAN_KEYS, SemanticSpanOptions, semantic_span};
pub(crate) use smart_quotes::{QuoteCharacters, quote_glyphs_for_locale};
pub use smart_quotes::{
    QuoteGlyphs, SmartQuotesOptions, is_smart_quote_locale_supported, smart_quote_locales,
    smart_quotes,
};
pub use svg_sanitize::{SanitizeResult, SanitizeSvgOptions, sanitize_svg};
pub use table_chart::{ChartTable, TableChartOptions, table_chart};
pub use tabs_mode::TabsMode;
pub use transforms::{
    DefaultAttributesOptions, InlineFootnotesToParenthesesOptions, TabNormalizeOptions,
    default_attributes, inline_footnotes_to_parentheses, tab_normalize,
};
pub use wikilinks::{UrlFn, UrlGenerator, WikilinkRequest, WikilinksOptions, wikilinks};

use super::json_payload::{copy_fields, copy_tree};
use super::{Entry, Error, Extension, ExtensionDeclaration};
use crate::ast::preorder::{View, WalkMut};
use crate::write::{ClaimLines, Definition, SourceScope};
use claim_chain::{Chain, Halt, HostClaim, JsonNode};
use serde_json::{Map, Value, json};
use std::sync::Arc;

/// The source form a matcher claims (C2-X-008 to C2-X-010), the `form` of
/// an extension node's `source`.
pub use crate::ast::ExtensionForm as Form;

/// An engine claimer on the arena tree, with the result of the JSON one
/// (carve-rs#4366): given the source name, the candidate and the arena, it
/// builds the parts of the extension node and moves the core node into its
/// fallback, or declines and leaves the candidate as it was.
pub(crate) struct Typed(
    pub(crate) for<'a> fn(&str, &mut crate::ast::Node<'a>, &'a crate::Arena) -> Option<Made<'a>>,
);

/// What a [`Typed`] claimer makes; the engine attaches name, version,
/// source, attributes and position.
pub(crate) struct Made<'a> {
    pub(crate) props: Option<Map<String, Value>>,
    pub(crate) payload: Option<Vec<crate::ast::owned::ExtensionPayload>>,
    pub(crate) slots: Option<crate::ast::owned::ExtensionSlots>,
    pub(crate) fallback: &'a mut [crate::ast::Node<'a>],
}

pub(crate) use claim::moved_fallback;

/// The registrations of one or more standard extensions.
#[derive(Debug, Default)]
#[non_exhaustive]
pub struct Bundle {
    /// Extensions registered with this bundle.
    pub extensions: Vec<Extension>,
    /// Source-form matchers registered with this bundle.
    pub matchers: Vec<Matcher>,
    /// Host fields registered with this bundle.
    pub host: HostFields,
}

/// Span keys from inside out, each with the attribute its value fills.
pub(crate) type KeyList = &'static [(&'static str, Option<&'static str>)];

/// The C2-H-075 span keys of a host, from inside out, each with the
/// attribute its value fills.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticKeys(KeyList);

impl SemanticKeys {
    /// Keys from a static table.
    #[must_use]
    pub const fn new(keys: &'static [(&'static str, Option<&'static str>)]) -> Self {
        Self(keys)
    }

    /// The keys, from inside out, with the attribute each value fills.
    #[must_use]
    pub const fn keys(&self) -> &'static [(&'static str, Option<&'static str>)] {
        self.0
    }
}

/// What a bundle sets on the host beside its registrations; the last
/// registration that sets a field wins.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct HostFields {
    /// The C2-H-075 span keys, replacing `abbr`, `time` and `kbd`.
    pub semantic_keys: Option<SemanticKeys>,
    /// The quote glyphs of `carve.smartQuotes` (C2-X-075).
    pub quotes: Option<QuoteGlyphs>,
}

impl HostFields {
    pub(crate) const fn is_empty(&self) -> bool {
        self.semantic_keys.is_none() && self.quotes.is_none()
    }

    pub(crate) fn merge(&mut self, later: Self) {
        if later.semantic_keys.is_some() {
            self.semantic_keys = later.semantic_keys;
        }
        if later.quotes.is_some() {
            self.quotes = later.quotes;
        }
    }

    /// C2-X-075: the quote glyphs and the apostrophe the host writes.
    pub(crate) fn quote_glyphs(&self) -> Option<crate::resolve::plain::QuoteGlyphs> {
        self.quotes.as_ref().map(QuoteGlyphs::row)
    }
}

impl Bundle {
    /// Merges bundles into one; two claims of one source name fail at
    /// registration (C2-X-014).
    #[must_use]
    pub fn merge(bundles: impl IntoIterator<Item = Self>) -> Self {
        let mut out = Self::default();
        for b in bundles {
            out.extensions.extend(b.extensions);
            out.matchers.extend(b.matchers);
            out.host.merge(b.host);
        }
        out
    }

    /// The bundle without its renderers: its nodes render their fallback.
    #[must_use]
    pub fn without_renderers(mut self) -> Self {
        for e in &mut self.extensions {
            e.renderers.clear();
        }
        self
    }
}

pub(crate) fn declaration(name: &str, slots: &[&str]) -> ExtensionDeclaration {
    ExtensionDeclaration {
        name: name.to_string(),
        version: "1".to_string(),
        required: false,
        slots: slots.iter().map(|s| (*s).to_string()).collect(),
    }
}

/// The standard extensions of this module by qualified name, with default
/// options; `None` for a name that is not one.
pub(crate) fn standard(name: &str) -> Option<Bundle> {
    if let Some(word) = name.strip_prefix("carve.fencedRender.") {
        return fenced::preset_word(word);
    }
    apparatus_standard(name)
        .or_else(|| standard_other(name))
        .or_else(|| navigation_standard(name))
}

/// The names of the nodes that the matchers of the enabled standard extensions claim, with the enabled names.
/// C2-X-064, C2-X-072: a bundle can claim nodes of other names than its own.
pub(crate) fn claimed_names<'n>(enabled: impl Iterator<Item = &'n str>) -> Vec<String> {
    let mut names = Vec::new();
    for name in enabled {
        names.push(name.to_string());
        if name == "carve.tabs" {
            names.push("carve.tab".into());
        }
        let bundle = standard(name).into_iter();
        names.extend(bundle.flat_map(|b| b.matchers).map(|m| m.extension));
    }
    names
}

fn apparatus_standard(name: &str) -> Option<Bundle> {
    match name {
        "carve.glossary" => Some(glossary(GlossaryOptions::default())),
        "carve.index" => Some(index(IndexOptions::default())),
        // C2-X-072 registers one way: the marker alone brings no bundle.
        "carve.term" => Some(glossary::glossary_term()),
        "carve.indexTerm" => Some(index_terms::index_marker()),
        // The named carve.cite path is the C2-X-058 core-text matcher.
        // The full citation bundle is registered explicitly or by references.
        "carve.references" => Some(citations(CitationsOptions::default())),
        _ => None,
    }
}

fn standard_other(name: &str) -> Option<Bundle> {
    match name {
        "carve.mathBlock" => Some(math_block(MathBlockOptions::default())),
        "carve.codeGroup" => Some(code_group(CodeGroupOptions::default())),
        "carve.codeCallouts" => Some(code_callouts(CodeCalloutsOptions::default())),
        "carve.details" => Some(details(DetailsOptions::default())),
        "carve.spoiler" | "carve.spoilerBlock" => {
            // C2-X-064 registers both matchers. C2-H-123 selects a renderer by name.
            let mut bundle = spoiler(SpoilerOptions::default());
            for member in &mut bundle.extensions {
                if member.declaration.name != name {
                    member.renderers.clear();
                }
            }
            Some(bundle)
        }
        "carve.listTable" => Some(list_table(ListTableOptions::default())),
        "carve.colorSwatch" => Some(color_swatch(ColorSwatchOptions::default())),
        "carve.tableChart" => Some(table_chart(TableChartOptions::default())),
        "carve.tabNormalize" => tab_normalize(TabNormalizeOptions::default()).ok(),
        "carve.inlineFootnotesToParentheses" => Some(inline_footnotes_to_parentheses(
            InlineFootnotesToParenthesesOptions::default(),
        )),
        "carve.semanticSpan" => Some(semantic_span(SemanticSpanOptions::default())),
        "carve.smartQuotes" => Some(smart_quotes(SmartQuotesOptions::default())),
        _ => None,
    }
}

fn navigation_standard(name: &str) -> Option<Bundle> {
    match name {
        "carve.externalLinks" => Some(external_links(ExternalLinksOptions::default())),
        "carve.headingPermalinks" => Some(heading_permalinks(HeadingPermalinksOptions::default())),
        "carve.headingNumbers" => Some(heading_numbers(HeadingNumbersOptions::default())),
        "carve.headingReference" => Some(heading_reference(HeadingReferenceOptions::default())),
        "carve.toc" => Some(table_of_contents(TableOfContentsOptions::default())),
        "carve.tocPlacement" => Some(toc_placement(TocPlacementOptions::default())),
        "carve.autolink" => Some(autolink(AutolinkOptions::default())),
        "carve.linkPolicy" => Some(link_policy(LinkPolicyOptions::default())),
        _ => None,
    }
}

/// The registered matchers of a host.
#[derive(Debug, Clone, Default)]
pub(crate) struct Matchers {
    list: Vec<Arc<Matcher>>,
    pub(super) tabs: bool,
}

impl Matchers {
    /// Claim on the owned AST, crossing into JSON only for a candidate node
    /// passed to host code. The source writer still sees the same node value.
    pub(crate) fn apply_owned(
        &self,
        doc: &mut crate::ast::owned::Document,
        opener: &dyn Fn(Option<&str>, usize) -> Option<String>,
        declared: &dyn Fn(&str) -> Option<ExtensionDeclaration>,
    ) -> Result<Vec<Entry>, Error> {
        let scope = SourceScope::new(doc.children.iter().filter_map(Definition::of_owned))
            .with_divs(self.div_names());
        let mut pass = Pass {
            matchers: self,
            opener,
            declared,
            scope,
            used: Vec::new(),
            entries: Vec::new(),
            lines: ClaimLines::default(),
            chain: Chain::default(),
        };
        owned_walk(&mut doc.children, &mut pass, 0).map_err(halted)?;
        let (used, entries) = (pass.used, pass.entries);
        if let Some(extensions) = declarations::merge(&used, doc.extensions.as_deref()) {
            doc.extensions = Some(extensions);
        }
        Ok(entries)
    }

    /// [`Matchers::apply_owned`] of a tree in an arena. Only a node a matcher
    /// can claim, and an extension node with slots, crosses into the owned
    /// tree; the rest of the tree is walked in place (carve-rs#4366). True in
    /// the second place when a claim changed the tree.
    pub(crate) fn apply_arena<'a>(
        &self,
        doc: &mut crate::ast::Document<'a>,
        arena: &'a crate::Arena,
        opener: &dyn Fn(Option<&str>, usize) -> Option<String>,
        declared: &dyn Fn(&str) -> Option<ExtensionDeclaration>,
    ) -> Result<(Vec<Entry>, bool), Error> {
        let scope = SourceScope::new(doc.children.iter().filter_map(Definition::of_arena))
            .with_divs(self.div_names());
        let mut pass = Pass {
            matchers: self,
            opener,
            declared,
            scope,
            used: Vec::new(),
            entries: Vec::new(),
            lines: ClaimLines::default(),
            chain: Chain::default(),
        };
        pass.claim_arena(doc.children, arena).map_err(halted)?;
        let (used, entries) = (pass.used, pass.entries);
        // Every claim declares the extension it used.
        let changed = !used.is_empty();
        if let Some(extensions) = declare_used(&used, doc.extensions) {
            doc.extensions = Some(arena.json(extensions));
        }
        Ok((entries, changed))
    }

    pub(crate) fn has_form(&self, form: Form) -> bool {
        self.list.iter().any(|m| m.form == form)
    }

    pub(crate) fn names(&self, form: Form) -> impl Iterator<Item = &str> {
        self.list
            .iter()
            .filter(move |m| m.form == form)
            .map(|m| m.name.as_str())
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &Matcher> {
        self.list.iter().map(AsRef::as_ref)
    }

    /// The qualified names that the inline matchers of the standard bundles give.
    pub(crate) fn inline_extensions(&self) -> impl Iterator<Item = &str> {
        self.list
            .iter()
            .filter(|m| m.form == Form::Inline && m.claimer.engine())
            .map(|m| m.extension.as_str())
    }

    /// Whether a standard bundle claims the inline `name` (C2-X-057, C2-X-058).
    pub(crate) fn claims_inline(&self, name: &str) -> bool {
        self.list
            .iter()
            .any(|m| m.form == Form::Inline && m.name == name && m.claimer.engine())
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Whether every matcher's claimer is engine code.
    pub(crate) fn engine_only(&self) -> bool {
        self.list.iter().all(|m| m.claimer.engine())
    }

    pub(crate) fn check(&self, m: &Matcher) -> Result<(), Error> {
        if self
            .list
            .iter()
            .any(|o| o.form == m.form && o.name == m.name)
        {
            return Err(Error::option(
                "extensions",
                format!(
                    "duplicate claim of the {} name {} by {}",
                    m.form.as_str(),
                    m.name,
                    m.extension
                ),
            ));
        }
        Ok(())
    }

    pub(crate) fn push(&mut self, m: Matcher) {
        self.list.push(Arc::new(m));
    }

    /// C2-X-005: claims core nodes in one pass after the core parse, outer
    /// nodes first, and declares the extensions the claims use (C2-A-017).
    /// `opener` gives the source name of the div at a file id and byte offset;
    /// `declared` the declaration of a qualified name.
    pub(crate) fn apply(
        &self,
        doc: &mut Value,
        opener: &dyn Fn(Option<&str>, usize) -> Option<String>,
        declared: &dyn Fn(&str) -> Option<ExtensionDeclaration>,
    ) -> Vec<Entry> {
        let mut pass = Pass {
            matchers: self,
            opener,
            declared,
            scope: SourceScope::new(definitions(doc.get("children"))).with_divs(self.div_names()),
            used: Vec::new(),
            entries: Vec::new(),
            lines: ClaimLines::default(),
            chain: Chain::default(),
        };
        if let Some(children) = doc.get_mut("children") {
            // No claim is on the chain here, so nothing is left to halt.
            let _ = pass.claim_tree(children, 0);
        }
        let Pass { used, entries, .. } = pass;
        if !used.is_empty() {
            let names: Vec<(&str, Value)> = used
                .iter()
                .map(|d| (d.name.as_str(), json!(d.slots)))
                .collect();
            super::standard::declare_names(doc, &names);
        }
        entries
    }
}

type OwnedNode = crate::ast::owned::Node;

/// The node an engine claimer is given beside the JSON node it reads.
static PLACEHOLDER: std::sync::LazyLock<OwnedNode> =
    std::sync::LazyLock::new(|| OwnedNode::ThematicBreak(Box::default()));

fn definitions(children: Option<&Value>) -> impl Iterator<Item = Definition> {
    children
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Definition::of_json)
}

/// The scope of the content of `node`: an include holds a file of its own (C2-N-023, C2-N-054).
pub(crate) fn included_scope(node: &Map<String, Value>, scope: &SourceScope) -> SourceScope {
    if node.get("type").and_then(Value::as_str) == Some("include") {
        scope.with(definitions(node.get("children")))
    } else {
        scope.clone()
    }
}

/// The error of a whole pass; a failed claim ends at its own link.
fn halted(halt: Halt) -> Error {
    match halt {
        Halt::Error(error) => error,
        Halt::Failed(..) => Error::option("extensions", "the result of a claim cannot be claimed"),
    }
}

/// Claims `node` for the first matcher that takes it. Gives the core node of
/// a claim by host code, with what the chain keeps of it.
fn claim_candidate(
    node: &mut OwnedNode,
    pass: &mut Pass<'_>,
) -> Result<Option<(OwnedNode, Value, HostClaim)>, Halt> {
    let fits = match node {
        OwnedNode::CodeBlock(code) => pass.names(Form::Fence, code.syntax.as_deref()),
        OwnedNode::Div(div) => pass.div_fits(div.pos.as_ref().map(crate::ast::owned::Pos::start)),
        OwnedNode::InlineExtension(ext) => {
            ext.version.is_none() && pass.names(Form::Inline, Some(&ext.name))
        }
        OwnedNode::LeafExtension(ext) => pass.names(Form::Leaf, Some(&ext.name)),
        _ => false,
    };
    // Only a node a matcher takes crosses into JSON for its claimer.
    if !fits {
        return Ok(None);
    }
    let value = crate::ast::owned::node_to_value(node)
        .map_err(|e| Error::option("extensions", e.to_string()))?;
    let Some((next, host)) = pass.claim_owned(&value, node)? else {
        return Ok(None);
    };
    let next = crate::ast::owned::node_from_value(Value::Object(next))
        .map_err(|e| Error::option("extensions", e.to_string()))?;
    let core = std::mem::replace(node, next);
    Ok(host.map(|host| (core, value, host)))
}

/// The place of a node in a claim walk of a tree: its level, counted again from
/// each include (C2-N-015), and the scope of its file.
type ClaimPlace = (usize, std::rc::Rc<SourceScope>);

/// The claim walk of an owned tree: a candidate is claimed first, then the
/// walk enters the node that stands in its place.
fn owned_walk(nodes: &mut [OwnedNode], pass: &mut Pass<'_>, depth: usize) -> Result<(), Halt> {
    let place = (depth, std::rc::Rc::new(pass.scope.clone()));
    owned_places(WalkMut::new(nodes, place), pass)
}

/// The claims at and below the nodes of `walk`. Only the result of a host
/// claim is walked in a call of its own: the chain decides what stands there.
fn owned_places(
    mut walk: WalkMut<'_, OwnedNode, ClaimPlace>,
    pass: &mut Pass<'_>,
) -> Result<(), Halt> {
    let outer = pass.scope.clone();
    while let Some((node, place)) = walk.next() {
        let (depth, scope) = &place;
        if *depth > crate::resolve::WALK_CAP {
            pass.chain.too_deep()?;
            continue;
        }
        pass.scope.clone_from(scope);
        if let Some((core, Value::Object(map), host)) = claim_candidate(node, pass)? {
            let at = pass.chain.len();
            let read = pass.enter(map, host).and_then(|()| {
                let mut inner = WalkMut::new(&mut [], place.clone());
                enter_claimed(&mut inner, node, &place);
                owned_places(inner, pass)
            });
            if pass.leave(at, read)?.is_none() {
                continue;
            }
            *node = core;
        }
        enter_claimed(&mut walk, node, &place);
    }
    pass.scope = outer;
    Ok(())
}

/// Walks what `node` holds next, without a fallback.
fn enter_claimed<'r>(
    walk: &mut WalkMut<'r, OwnedNode, ClaimPlace>,
    node: &'r mut OwnedNode,
    (depth, scope): &ClaimPlace,
) {
    let place = if let OwnedNode::Include(include) = node {
        let children = include.children.iter().flatten();
        let inner = scope.with(children.filter_map(Definition::of_owned));
        (1, std::rc::Rc::new(inner))
    } else {
        (depth + 1, scope.clone())
    };
    walk.enter(node, View::Shown, &place);
}

/// The claims inside the slots of an extension node.
fn walk_slots(
    slots: Option<&mut crate::ast::owned::ExtensionSlots>,
    pass: &mut Pass<'_>,
    depth: usize,
) -> Result<(), Halt> {
    for slot in slots
        .into_iter()
        .flat_map(crate::ast::owned::ExtensionSlots::iter_mut)
    {
        owned_walk(&mut slot.nodes, pass, depth)?;
    }
    Ok(())
}

/// The `extensions` of a tree with the declarations of the claims used
/// added (C2-A-017); `None` when no claim was used.
fn declare_used(used: &[ExtensionDeclaration], extensions: Option<&Value>) -> Option<Value> {
    if used.is_empty() {
        return None;
    }
    let names: Vec<(&str, Value)> = used
        .iter()
        .map(|d| (d.name.as_str(), json!(d.slots)))
        .collect();
    let mut declaration = json!({"extensions": extensions});
    super::standard::declare_names(&mut declaration, &names);
    declaration.get("extensions").cloned()
}

/// Names the file on the nodes of each snippet copy and declares the names (C2-N-092, C2-X-054).
pub(crate) fn name_snippets<'a>(doc: &mut crate::ast::Document<'a>, arena: &'a crate::Arena) {
    if crate::snippet::expand::name_copies(doc, arena) {
        let declared = declare_used(
            &[declaration(crate::resolve::files::COPY_FILE, &[])],
            doc.extensions,
        );
        doc.extensions = declared.map(|declared| arena.json(declared));
    }
}

fn is_extension(map: &Map<String, Value>) -> bool {
    matches!(
        map.get("type").and_then(Value::as_str),
        Some("block_extension" | "inline_extension")
    )
}

/// Whether the claim pass walks into the member `key`.
fn descends(key: &str, extension: bool) -> bool {
    let skipped = matches!(
        key,
        "source" | "pos" | "attrs" | "props" | "payload" | "data"
    );
    !(skipped || (extension && key == "fallback"))
}

/// The state of one claim pass.
struct Pass<'a> {
    matchers: &'a Matchers,
    opener: &'a dyn Fn(Option<&str>, usize) -> Option<String>,
    declared: &'a dyn Fn(&str) -> Option<ExtensionDeclaration>,
    /// What the file of the visited node defines.
    scope: SourceScope,
    used: Vec<ExtensionDeclaration>,
    entries: Vec<Entry>,
    lines: ClaimLines,
    /// The host claims whose results hold the node being read.
    chain: Chain,
}

impl Pass<'_> {
    /// Claims the nodes at and below `tree`, outer nodes first. `depth` counts
    /// the objects around it.
    fn claim_tree(&mut self, tree: &mut Value, depth: usize) -> Result<(), Halt> {
        let mut pending = vec![(tree, self.scope.clone(), depth)];
        while let Some((v, scope, depth)) = pending.pop() {
            match v {
                Value::Array(items) => {
                    pending.extend(items.iter_mut().rev().map(|v| (v, scope.clone(), depth)));
                }
                Value::Object(map) => {
                    if depth > crate::resolve::WALK_CAP {
                        self.chain.too_deep()?;
                    }
                    let scope = included_scope(map, &scope);
                    self.scope.clone_from(&scope);
                    if let Some((next, host)) = self.claim(map)? {
                        let core = std::mem::replace(map, next);
                        if let Some(host) = host
                            && self.claim_result(map, core, host, depth)?
                        {
                            continue;
                        }
                    }
                    let extension = is_extension(map);
                    // Counted again from each include (C2-N-015).
                    let includes = map.get("type").is_some_and(|ty| ty == "include");
                    let below = if includes { 1 } else { depth + 1 };
                    pending.extend(
                        map.iter_mut()
                            .filter(|(key, _)| descends(key, extension))
                            .map(|(_, child)| (child, scope.clone(), below)),
                    );
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Claims the nodes in `made`, the result of a host claim of `core`. False
    /// if they cannot be claimed: `made` is the core node again.
    fn claim_result(
        &mut self,
        made: &mut JsonNode,
        core: JsonNode,
        host: HostClaim,
        depth: usize,
    ) -> Result<bool, Halt> {
        let at = self.chain.len();
        let scope = self.scope.clone();
        let read = self.enter(core, host).and_then(|()| {
            // The order in which `claim_tree` takes the members of a node.
            for (_, child) in made.iter_mut().rev().filter(|(key, _)| descends(key, true)) {
                self.scope.clone_from(&scope);
                self.claim_tree(child, depth + 1)?;
            }
            Ok(())
        });
        self.scope = scope;
        let core = self.leave(at, read)?;
        let ends = core.is_none();
        if let Some(core) = core {
            *made = core;
        }
        Ok(ends)
    }

    /// Whether a matcher of `form` claims the source name `name`.
    fn names(&self, form: Form, name: Option<&str>) -> bool {
        name.is_some_and(|name| {
            self.matchers
                .list
                .iter()
                .any(|m| m.form == form && m.name == name)
        })
    }

    /// Whether a div matcher claims the div opened at byte `start` of the top file.
    fn div_fits(&self, start: Option<usize>) -> bool {
        self.matchers.has_form(Form::Div)
            && start
                .is_some_and(|start| self.names(Form::Div, (self.opener)(None, start).as_deref()))
    }

    /// [`claim_candidate`]'s test of an arena node.
    fn may_claim(&self, node: &crate::ast::Node<'_>) -> bool {
        use crate::ast::Node;
        match node {
            Node::CodeBlock(code) => self.names(Form::Fence, code.syntax),
            Node::Div(div) => self.div_fits(div.pos.map(|pos| pos.start())),
            Node::InlineExtension(ext) => {
                ext.version.is_none() && self.names(Form::Inline, Some(ext.name))
            }
            Node::LeafExtension(ext) => self.names(Form::Leaf, Some(ext.name)),
            _ => false,
        }
    }

    /// The claims at and below `nodes`, outer nodes first.
    fn claim_arena<'a>(
        &mut self,
        nodes: &mut [crate::ast::Node<'a>],
        arena: &'a crate::Arena,
    ) -> Result<(), Halt> {
        use crate::ast::Node;
        let mut walk = WalkMut::new(nodes, 0);
        while let Some((node, depth)) = walk.next() {
            // Counted again from each include (C2-N-015).
            if depth > crate::resolve::WALK_CAP {
                continue;
            }
            let slots = match node {
                Node::BlockExtension(ext) => ext.slots.is_some(),
                Node::InlineExtension(ext) => ext.slots.is_some(),
                _ => false,
            };
            let candidate = !slots && self.may_claim(node);
            let authored = node.payload_addr();
            let typed = if candidate {
                self.claim_typed(node, arena, depth)?
            } else {
                None
            };
            let owned = typed.is_none() && (slots || candidate);
            if owned {
                let mut owned = node.owned_deep(arena);
                owned_walk(std::slice::from_mut(&mut owned), self, depth)?;
                *node = owned.in_arena_deep(arena);
            }
            if owned || typed == Some(true) {
                crate::snippet::expand::keep_mark(authored, node);
                continue;
            }
            let below = if matches!(node, Node::Include(_)) {
                1
            } else {
                depth + 1
            };
            walk.enter(node, View::Children, &below);
        }
        Ok(())
    }

    /// The claim of a candidate by a typed engine claimer: `None` when its
    /// matcher has none, so the owned claim runs; `Some(true)` when it was
    /// claimed, with the claims inside its slots made; `Some(false)` when the
    /// core node stays and the walk enters it.
    fn claim_typed<'a>(
        &mut self,
        node: &mut crate::ast::Node<'a>,
        arena: &'a crate::Arena,
        depth: usize,
    ) -> Result<Option<bool>, Halt> {
        use crate::ast::Node;
        let (form, name) = match node {
            Node::CodeBlock(code) => (Form::Fence, code.syntax.map(str::to_string)),
            Node::Div(div) => (
                Form::Div,
                div.pos.and_then(|pos| (self.opener)(None, pos.start())),
            ),
            _ => return Ok(None),
        };
        let matchers = self.matchers;
        let Some(m) = name.and_then(|name| {
            matchers
                .list
                .iter()
                .find(|m| m.form == form && m.name == name)
        }) else {
            return Ok(None);
        };
        let (Some(typed), Some(decl)) = (m.claimer.typed(), (self.declared)(&m.extension)) else {
            return Ok(None);
        };
        let source = match node {
            Node::CodeBlock(code) => Some(claim::typed_fence_source(&m.name, code)?),
            _ => super::standard::div_source_typed(
                node,
                &m.name,
                &self.scope,
                self.opener,
                &mut self.lines,
            ),
        };
        let Some(source) = source else {
            self.fail(
                "extension-transform-failed",
                &format!(
                    "The extension {} could not write its claim source; the core node was retained",
                    m.extension
                ),
            );
            return Ok(Some(false));
        };
        let (attrs, lang, dir, pos) = match node {
            Node::CodeBlock(code) => (code.attrs, code.lang, code.dir, code.pos),
            Node::Div(div) => (
                div.attrs.and_then(|a| remaining_typed(a, arena)),
                div.lang,
                div.dir,
                div.pos,
            ),
            _ => return Ok(None),
        };
        let Some(made) = (typed.0)(&m.name, node, arena) else {
            return Ok(Some(false));
        };
        let mut slots = made.slots;
        walk_slots(slots.as_mut(), self, depth + 1)?;
        let source: crate::ast::owned::ExtensionSource = crate::ast::owned::from_value(source)
            .map_err(|e| Error::option("extensions", e.to_string()))?;
        let ext = crate::ast::BlockExtension {
            name: arena.str(&m.extension),
            version: arena.str(&decl.version),
            props: made.props.as_ref().map(|v| arena.map(v)),
            payload: made
                .payload
                .as_deref()
                .map(|v| crate::ast::extension::payloads_in_arena(v, arena)),
            slots: slots.as_ref().map(|v| v.in_arena(arena)),
            fallback: made.fallback,
            source: Some(&*arena.alloc(source.in_arena(arena))),
            attrs,
            lang,
            dir,
            pos,
            ..Default::default()
        };
        *node = Node::BlockExtension(arena.alloc(ext));
        if !self.used.iter().any(|d| d.name == decl.name) {
            self.used.push(decl);
        }
        Ok(Some(true))
    }

    /// The source name of a code block or div.
    fn source_name(&self, node: &JsonNode) -> Option<String> {
        claim::json_source_name(node, self.opener)
    }

    fn fail(&mut self, code: &str, message: &str) {
        self.entries.push(entry(code, message));
    }

    fn claim(&mut self, map: &JsonNode) -> Result<Option<MadeNode>, Halt> {
        self.claim_in(map, None, None)
    }

    /// [`Pass::claim`] of an owned node and its value, which the claim reads
    /// without a copy.
    fn claim_owned(&mut self, node: &Value, typed: &OwnedNode) -> Result<Option<MadeNode>, Halt> {
        match node.as_object() {
            Some(map) => self.claim_in(map, Some(node), Some(typed)),
            None => Ok(None),
        }
    }

    fn claim_in(
        &mut self,
        map: &JsonNode,
        whole: Option<&Value>,
        typed: Option<&OwnedNode>,
    ) -> Result<Option<MadeNode>, Halt> {
        let Some(ty @ ("code_block" | "div" | "inline_extension" | "leaf_extension")) =
            map.get("type").and_then(Value::as_str)
        else {
            return Ok(None);
        };
        let name = self.source_name(map);
        let mut copy = None;
        let mut decoded = None;
        let matchers = self.matchers;
        for m in &matchers.list {
            if !fits(m, ty, name.as_deref(), map) {
                continue;
            }
            let node: &Value = match whole {
                Some(whole) => whole,
                None => copy.get_or_insert_with(|| copy_fields(map)),
            };
            let typed: &OwnedNode = match typed {
                Some(typed) => typed,
                // Engine claimers read the JSON node only.
                None if m.claimer.engine() => &PLACEHOLDER,
                None => match decoded {
                    Some(ref decoded) => decoded,
                    None => match crate::ast::owned::node_from_value(copy_tree(node)) {
                        Ok(owned) => decoded.insert(owned),
                        Err(e) => {
                            self.fail(
                                "extension-transform-failed",
                                &format!(
                                    "The extension {} could not read its claimed node: {e}; the core node was retained",
                                    m.extension
                                ),
                            );
                            return Ok(None);
                        }
                    },
                },
            };
            match self.try_claim(m, map, node, typed)? {
                Attempt::Declined => {}
                Attempt::Retained => return Ok(None),
                Attempt::Claimed(out, host) => return Ok(Some((out, host))),
            }
        }
        Ok(None)
    }

    fn try_claim(
        &mut self,
        m: &Matcher,
        map: &JsonNode,
        node: &Value,
        typed: &OwnedNode,
    ) -> Result<Attempt, Halt> {
        let source = match m.form {
            Form::Div => super::standard::div_source(
                node,
                &m.name,
                &self.scope,
                self.opener,
                &mut self.lines,
            ),
            form => claim::source_record(form, &m.name, map, &self.scope),
        };
        let Some(source) = source else {
            self.fail(
                "extension-transform-failed",
                &format!(
                    "The extension {} could not write its claim source; the core node was retained",
                    m.extension
                ),
            );
            return Ok(Attempt::Retained);
        };
        // C2-X-029: a claimed node that its transform keeps would give the
        // same result without end, so it stays core.
        if !m.claimer.engine() {
            if self.chain.repeats(map, (&source).into()) {
                return Ok(Attempt::Retained);
            }
            if let Some(reason) = self.chain.failed(&m.extension, map, (&source).into())? {
                self.fail_result(&m.extension, reason);
                return Ok(Attempt::Retained);
            }
        }
        let claim = Claim {
            form: m.form,
            name: &m.name,
            node: typed,
            file: map
                .get("pos")
                .and_then(|pos| pos.get("file"))
                .and_then(Value::as_str),
            // Engine claimers read the JSON node and record only.
            source: if m.claimer.engine() {
                ClaimSource::blank(m.form)
            } else {
                ClaimSource::of(m.form, &source)
            },
            json: node,
            opener: self.opener,
        };
        let made = match m.claimer.claim_json(&claim) {
            Ok(None) => return Ok(Attempt::Declined),
            Ok(Some(made)) => made,
            Err(e) => {
                self.fail(
                    "extension-transform-failed",
                    &format!(
                        "The extension {} transform failed: {e}; the core source node was retained",
                        m.extension
                    ),
                );
                return Ok(Attempt::Retained);
            }
        };
        let host = (!m.claimer.engine()).then(|| HostClaim {
            extension: m.extension.clone(),
            source: source.clone(),
            used: self.used.len(),
        });
        let decl = (self.declared)(&m.extension);
        let Some((decl, out)) =
            decl.and_then(|d| finish(m, made, map, source, &d).map(|out| (d, out)))
        else {
            self.fail(
                "extension-fallback-rendered",
                &format!(
                    "Invalid transform of {}; the core source node was retained",
                    m.extension
                ),
            );
            return Ok(Attempt::Retained);
        };
        if !m.claimer.engine() {
            self.lines.clear();
        }
        if !self.used.iter().any(|d| d.name == decl.name) {
            self.used.push(decl);
        }
        Ok(Attempt::Claimed(out, host))
    }
}

enum Attempt {
    Declined,
    Retained,
    Claimed(JsonNode, Option<HostClaim>),
}

/// The node a claim made, and the claim if host code made it.
type MadeNode = (JsonNode, Option<HostClaim>);

fn fits(m: &Matcher, ty: &str, name: Option<&str>, map: &JsonNode) -> bool {
    match m.form {
        Form::Fence => ty == "code_block" && name == Some(m.name.as_str()),
        Form::Div => ty == "div" && name == Some(m.name.as_str()),
        Form::Inline => {
            ty == "inline_extension"
                && map.get("version").is_none()
                && map.get("name").and_then(Value::as_str) == Some(m.name.as_str())
        }
        Form::Leaf => {
            ty == "leaf_extension"
                && map.get("name").and_then(Value::as_str) == Some(m.name.as_str())
        }
    }
}

/// C2-X-031: the claimed node of the right type, name and version, with the
/// source, attributes and position of the core node attached; `None` when
/// it is not valid.
fn finish(
    m: &Matcher,
    made: Value,
    map: &JsonNode,
    source: Value,
    decl: &ExtensionDeclaration,
) -> Option<JsonNode> {
    let want = if m.form == Form::Inline {
        "inline_extension"
    } else {
        "block_extension"
    };
    let text = |k: &str| made.get(k).and_then(Value::as_str);
    if text("type") != Some(want)
        || text("name") != Some(m.extension.as_str())
        || text("version") != Some(decl.version.as_str())
    {
        return None;
    }
    let Value::Object(mut out) = made else {
        return None;
    };
    out.insert("source".into(), source);
    let attrs = map.get("attrs").and_then(|a| {
        if m.form == Form::Div {
            remaining_attrs(a)
        } else {
            Some(a.clone())
        }
    });
    if let Some(attrs) = attrs {
        out.insert("attrs".into(), attrs);
    }
    for key in ["pos", "lang", "dir"] {
        if let Some(value) = map.get(key) {
            out.insert(key.into(), value.clone());
        }
    }
    core_fallbacks(&mut out);
    let out = Value::Object(out);
    if !m.claimer.engine() && !reads_back(&out, decl, m.form) {
        return None;
    }
    match out {
        Value::Object(out) => Some(out),
        _ => None,
    }
}

/// C2-X-022: a fallback holds no extension node, so a claimed body copied
/// into one gives each of its unqualified inline extensions as the span the
/// renderer writes for it (C2-A-124). The qualified nodes a claim makes in
/// its slots, as the tabs of a group, are lowered too.
pub(crate) fn core_fallbacks(node: &mut JsonNode) {
    if let Some(fallback) = node.get_mut("fallback") {
        unclaim(fallback);
        if holds_core_extension(fallback) {
            lower_core_extensions(fallback);
        }
    }
    let Some(Value::Object(slots)) = node.get_mut("slots") else {
        return;
    };
    for child in slots.values_mut().filter_map(Value::as_array_mut).flatten() {
        if let Value::Object(child) = child {
            let qualified = child
                .get("name")
                .and_then(Value::as_str)
                .is_some_and(|name| name.contains('.'));
            if qualified && is_extension(child) {
                core_fallbacks(child);
            }
        }
    }
}

/// Gives each claimed node below `value` as its own fallback: the tabs of a claimed body are claimed after their content.
pub(crate) fn unclaim(value: &mut Value) {
    let mut open = vec![value];
    while let Some(value) = open.pop() {
        match value {
            Value::Array(items) => {
                if items.iter().any(is_claimed) {
                    let nodes = std::mem::take(items).into_iter();
                    *items = nodes.flat_map(own_fallback).collect();
                }
                open.extend(items);
            }
            Value::Object(map) => open.extend(map.values_mut()),
            _ => {}
        }
    }
}

fn is_claimed(node: &Value) -> bool {
    node.as_object().is_some_and(is_extension)
        && node["name"].as_str().is_some_and(|name| name.contains('.'))
}

fn own_fallback(mut node: Value) -> Vec<Value> {
    if !is_claimed(&node) {
        return vec![node];
    }
    if node.get("type").and_then(Value::as_str) == Some("inline_extension")
        && node.pointer("/source/form").and_then(Value::as_str) == Some("inline")
        && node
            .get("fallback")
            .and_then(Value::as_array)
            .is_some_and(|fallback| !fallback.is_empty())
        && let Some(name) = node.pointer("/source/name").and_then(Value::as_str)
    {
        let name = name.to_string();
        let mut core = Map::new();
        core.insert("type".into(), "inline_extension".into());
        core.insert("name".into(), name.into());
        core.insert(
            "children".into(),
            node.get_mut("fallback")
                .map_or_else(|| json!([]), Value::take),
        );
        for key in ["attrs", "pos", "lang", "dir"] {
            if let Some(value) = node.get(key) {
                core.insert(key.into(), value.clone());
            }
        }
        let mut core = Value::Object(core);
        lower_core_extensions(&mut core);
        return vec![core];
    }
    match node.get_mut("fallback").map(Value::take) {
        Some(Value::Array(fallback)) => fallback,
        _ => Vec::new(),
    }
}

fn core_extension(map: &JsonNode) -> bool {
    map.get("type").and_then(Value::as_str) == Some("inline_extension")
        && map
            .get("name")
            .and_then(Value::as_str)
            .is_some_and(|name| !name.contains('.'))
}

pub(crate) fn holds_core_extension(value: &Value) -> bool {
    let mut open = vec![value];
    while let Some(value) = open.pop() {
        match value {
            Value::Array(items) => open.extend(items),
            Value::Object(map) if core_extension(map) => return true,
            Value::Object(map) => {
                let extension = is_extension(map);
                let inner = map.iter().filter(|(key, _)| descends(key, extension));
                open.extend(inner.map(|(_, child)| child));
            }
            _ => {}
        }
    }
    false
}

/// The unqualified inline extensions of `value` as the spans that the renderer writes for them (C2-A-124).
pub(crate) fn lower_core_extensions(value: &mut Value) {
    let mut open = vec![value];
    while let Some(value) = open.pop() {
        match value {
            Value::Array(items) => open.extend(items),
            Value::Object(map) => {
                if core_extension(map) {
                    *map = core_span(map);
                }
                let extension = is_extension(map);
                let inner = map.iter_mut();
                let inner = inner.filter(|(key, _)| descends(key, extension));
                open.extend(inner.map(|(_, child)| child));
            }
            _ => {}
        }
    }
}

/// The span of an unqualified inline extension, with the children as they are.
fn core_span(map: &mut JsonNode) -> JsonNode {
    let name = map.get("name").and_then(Value::as_str).unwrap_or_default();
    let attrs = map.get("attrs");
    let mut span_attrs = Map::new();
    if let Some(id) = attrs.and_then(|a| a.get("id")) {
        span_attrs.insert("id".into(), id.clone());
    }
    let mut cls = vec![Value::from(format!("ext-{name}"))];
    cls.extend(classes(attrs));
    span_attrs.insert("classes".into(), Value::Array(cls));
    if let Some(key_values) = attrs.and_then(|a| a.get("keyValues")) {
        span_attrs.insert("keyValues".into(), key_values.clone());
    }
    let children = map.remove("children").unwrap_or_else(|| json!([]));
    let mut span = Map::new();
    span.insert("type".into(), "span".into());
    span.insert("attrs".into(), Value::Object(span_attrs));
    span.insert("children".into(), children);
    for key in ["pos", "lang", "dir"] {
        if let Some(value) = map.remove(key) {
            span.insert(key.into(), value);
        }
    }
    span
}

/// C2-X-031: the claimed node passes the reader checks in a document that
/// declares its extension.
fn reads_back(node: &Value, decl: &ExtensionDeclaration, form: Form) -> bool {
    let child = if form == Form::Inline {
        json!({"type": "paragraph", "children": [node]})
    } else {
        node.clone()
    };
    let doc = json!({
        "type": "document",
        "astVersion": "3.0",
        "extensions": [{"name": decl.name, "version": decl.version, "required": false, "slots": decl.slots}],
        "children": [child],
    });
    crate::reader::read_tree_json_with(&doc.to_string(), std::slice::from_ref(decl)).is_ok()
}

/// [`remaining_attrs`] of typed attributes.
fn remaining_typed<'a>(
    attrs: &'a crate::ast::Attrs<'a>,
    arena: &'a crate::Arena,
) -> Option<&'a crate::ast::Attrs<'a>> {
    let rest = crate::ast::Attrs {
        classes: attrs.classes.get(1..).unwrap_or(&[]),
        ..*attrs
    };
    (!rest.is_empty()).then(|| &*arena.alloc(rest))
}

/// C2-X-009: the attributes of a claimed div after its source name class.
fn remaining_attrs(attrs: &Value) -> Option<Value> {
    let mut rest = attrs.as_object()?.clone();
    if let Some(classes) = rest.get_mut("classes").and_then(Value::as_array_mut) {
        if !classes.is_empty() {
            classes.remove(0);
        }
        if classes.is_empty() {
            rest.remove("classes");
        }
    }
    (!rest.is_empty()).then_some(Value::Object(rest))
}

fn entry(code: &str, message: &str) -> Entry {
    Entry {
        code: code.into(),
        severity: "warning".into(),
        channel: "render-loss".into(),
        message: message.to_string(),
        path: None,
        range: None,
        file: None,
        foreign_type: None,
        assessment: None,
        included_by: Vec::new(),
        mark: crate::api::WriterMark::None,
    }
}

pub(crate) fn classes(attrs: Option<&Value>) -> Vec<Value> {
    attrs
        .and_then(|a| a.get("classes"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// The code block a fence claim carries as its fallback, without the
/// attributes that move to the extension node (C2-X-035).
pub(crate) fn bare_fallback(node: &Value) -> Value {
    let mut copy = node.clone();
    if let Some(map) = copy.as_object_mut() {
        map.remove("attrs");
        map.remove("lang");
        map.remove("dir");
    }
    copy
}

/// The fence body without its final line break.
pub(crate) fn fence_source(value: &str) -> &str {
    value.strip_suffix('\n').unwrap_or(value)
}
