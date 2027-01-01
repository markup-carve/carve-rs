//! The options of `options.json` that affect parse, resolution and HTML
//! (C2-H-137). Defaults come from the generated tables.

use crate::api::deep_view::{is_away, on_caller};
use crate::option_names::option_names;
use crate::tables;
use std::collections::BTreeMap;

/// `headingIds` (C2-H-131).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum HeadingIds {
    /// `off`.
    Off,
    /// `keep-case`, the default.
    #[default]
    KeepCase,
    /// `lower`.
    Lower,
    /// `ascii`.
    Ascii,
    /// `ascii-strict`.
    AsciiStrict,
    /// `ascii-lower`.
    AsciiLower,
    /// `ascii-strict-lower`.
    AsciiStrictLower,
}


/// `urlPolicy` (C2-H-128): a deny list or an allow list of schemes.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum UrlPolicy {
    /// Every scheme except these is allowed.
    Deny(Vec<String>),
    /// Only these schemes are allowed.
    Allow(Vec<String>),
}

impl Default for UrlPolicy {
    fn default() -> Self {
        Self::Deny(
            tables::DEFAULT_DENIED_SCHEMES
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
        )
    }
}

/// `profile` (C2-H-129).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Profile {
    /// `full`, the default.
    #[default]
    Full,
    /// `article`.
    Article,
    /// `comment`.
    Comment,
    /// `minimal`.
    Minimal,
}


/// `softBreak` (C2-H-203): how a `soft_break` is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum SoftBreak {
    /// `newline`, the default.
    #[default]
    Newline,
    /// `space`.
    Space,
    /// `br`.
    Br,
}


/// `mode` (C2-H-122).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Mode {
    /// `interactive`, the default.
    #[default]
    Interactive,
    /// `static`.
    Static,
}

option_names!(HeadingIds, "headingIds",
    Off => "off",
    KeepCase => "keep-case",
    Lower => "lower",
    Ascii => "ascii",
    AsciiStrict => "ascii-strict",
    AsciiLower => "ascii-lower",
    AsciiStrictLower => "ascii-strict-lower",
);
option_names!(Profile, "profile",
    Full => "full",
    Article => "article",
    Comment => "comment",
    Minimal => "minimal",
);
option_names!(SoftBreak, "softBreak", Newline => "newline", Space => "space", Br => "br");
option_names!(Mode, "mode", Interactive => "interactive", Static => "static");

/// The options of `parse` (C2-H-137): only the settings the parse stage
/// reads. Render settings live in [`RenderOptions`].
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ParseOptions {
    /// Keep source positions in the returned tree.
    pub positions: bool,
    /// `headingIds` (C2-H-131).
    pub heading_ids: HeadingIds,
    /// C2-N-003: the resolver and limits of include expansion; `None` expands nothing.
    pub includes: Option<crate::include::Includes>,
    /// `profile` (C2-H-129): it bounds the source length.
    pub profile: Profile,
}

impl Default for ParseOptions {
    fn default() -> Self {
        Self {
            positions: true,
            heading_ids: HeadingIds::default(),
            includes: None,
            profile: Profile::default(),
        }
    }
}

impl ParseOptions {
    /// The render options the parse stage runs with: these settings, every
    /// other one at its default.
    pub(crate) fn render_options(&self) -> RenderOptions {
        RenderOptions {
            positions: self.positions,
            heading_ids: self.heading_ids,
            includes: self.includes.clone(),
            profile: self.profile,
            ..RenderOptions::parse_defaults()
        }
    }
}

/// The render options. A render from source parses with their parse settings
/// (see [`RenderOptions::parse_options`]).
#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)] // the option list is booleans by spec (C2-H-137)
#[non_exhaustive]
pub struct RenderOptions {
    /// Whether a tree parsed on the way keeps positions; [`ParseOptions`] sets it.
    pub(crate) positions: bool,
    /// Whether the consumer reads the tree paths of parse findings (C2-T-020).
    pub(crate) parse_paths: crate::parse_paths::Mode,
    /// `headingIds` (C2-H-131).
    pub heading_ids: HeadingIds,
    /// `mode` (C2-H-122).
    pub mode: Mode,
    /// `symbols`.
    pub symbols: BTreeMap<String, String>,
    /// `labels` (C2-H-125).
    pub labels: crate::labels::Labels,
    /// `sourceLines` (C2-H-127).
    pub source_lines: bool,
    /// `sections` (C2-H-127).
    pub sections: bool,
    /// `smartTypography` (C2-H-127).
    pub smart_typography: bool,
    /// `roundtrip` (C2-H-127).
    pub roundtrip: bool,
    /// C2-H-096: honor the requested cross-reference display form in HTML.
    pub xref_display: bool,
    /// C2-H-223: prefix emitted HTML identifiers and references to them.
    pub id_prefix: String,
    /// `rawHtml` (C2-H-127).
    pub raw_html: bool,
    /// `urlPolicy` (C2-H-128).
    pub url_policy: UrlPolicy,
    /// `profile` (C2-H-129).
    pub profile: Profile,
    /// `strictLosses` (C2-H-130).
    pub strict_losses: bool,
    /// C2-H-203.
    pub soft_break: SoftBreak,
    /// C2-H-204: render-loss codes left out of the record and of `strict_losses`.
    pub allow_losses: Vec<crate::api::DiagnosticCode>,
    /// C2-H-205: the render-loss entries the record keeps.
    pub max_losses: usize,
    /// C2-H-208: added to every heading level of the render view, 0 to 5.
    pub heading_shift: u8,
    /// `social` (C2-H-126).
    pub social: Option<Social>,
    /// C2-H-126: the `resolveMention`, `resolveTag` and `context` fields of
    /// `social`, kept beside the templates of [`Social`].
    pub social_resolvers: Option<SocialResolvers>,
    /// C2-N-003: the resolver and limits of include expansion; `None` expands nothing.
    pub includes: Option<crate::include::Includes>,
    /// C2-H-206, C2-H-207: the host's renderer of ordinary code blocks.
    pub code_block_renderer: Option<CodeBlockRenderer>,
    /// C2-H-052: set by a render whose output holds escaped raw HTML.
    pub(crate) raw_html_escaped: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}

/// `codeBlockRenderer` (C2-H-206, C2-H-207): a host function from a
/// [`CodeBlockRequest`] to the HTML written in place of the block, or `None`
/// for the default. The HTML is trusted: no filter or profile touches it.
///
/// ```
/// use carve::api::{CodeBlockRenderer, RenderOptions};
///
/// let mut opts = RenderOptions::default();
/// opts.code_block_renderer = Some(CodeBlockRenderer::new(|request| {
///     (request.node.syntax.as_deref() == Some("ts"))
///         .then(|| format!("<div class=\"hl\">{}</div>", request.default_html))
/// }));
/// let html = carve::api::render("```ts\nx\n```\n", &opts)?;
/// assert_eq!(html, "<div class=\"hl\"><pre><code class=\"language-ts\">x\n</code></pre></div>");
/// # Ok::<(), carve::api::Error>(())
/// ```
#[derive(Clone)]
pub struct CodeBlockRenderer(std::sync::Arc<CodeBlockFn>);

/// What a [`CodeBlockRenderer`] is called with (C2-H-206).
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct CodeBlockRequest<'r> {
    /// The code block; inside a figure, without its caption and figure attributes.
    pub node: &'r crate::ast::owned::CodeBlock,
    /// The HTML the block renders to without the renderer.
    pub default_html: &'r str,
}

/// The host function of a [`CodeBlockRenderer`].
pub type CodeBlockFn = dyn Fn(&CodeBlockRequest<'_>) -> Option<String> + Send + Sync;

impl CodeBlockRenderer {
    /// The renderer of a host function.
    pub fn new(
        render: impl Fn(&CodeBlockRequest<'_>) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        Self(std::sync::Arc::new(render))
    }

    pub(crate) fn call(
        &self,
        node: &crate::ast::owned::CodeBlock,
        default_html: &str,
    ) -> Option<String> {
        if is_away() {
            let render = std::sync::Arc::clone(&self.0);
            // Kept here, as it can be too deep to drop there.
            let node = std::sync::Arc::new(node.clone());
            let (lent, default_html) = (std::sync::Arc::clone(&node), default_html.to_string());
            return on_caller(move || {
                render(&CodeBlockRequest {
                    node: &lent,
                    default_html: &default_html,
                })
            });
        }
        crate::resolve::fragment::suspended(|| (self.0)(&CodeBlockRequest { node, default_html }))
    }
}

impl std::fmt::Debug for CodeBlockRenderer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CodeBlockRenderer(..)")
    }
}

/// URL templates for mentions and tags (C2-H-126). Gap G-022: the
/// specification names no template syntax; as in the oracle, every
/// `{name}` in a template is replaced by the mention's target or the tag's
/// name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Social {
    /// The URL template of a mention.
    pub mention_url: Option<String>,
    /// The URL template of a tag.
    pub tag_url: Option<String>,
}

/// C2-H-126: the resolvers of `social`. A resolver is final: where it is
/// given, the template of its pair is not read, and a name it returns `None`
/// or an empty URL for, or panics on, renders as the inert span.
///
/// ```
/// use carve::api::{RenderOptions, SocialKind, SocialResolver, SocialResolvers};
///
/// let mut opts = RenderOptions::default();
/// let mut resolvers = SocialResolvers::default();
/// resolvers.resolve_mention = Some(SocialResolver::new(|request| {
///     assert_eq!(request.kind, SocialKind::Mention);
///     (request.name == "alice").then(|| "/u/alice".to_string())
/// }));
/// opts.social_resolvers = Some(resolvers);
/// let html = carve::api::render("@alice @bob\n", &opts)?;
/// assert_eq!(
///     html,
///     "<p><a class=\"mention\" href=\"/u/alice\">@alice</a> <span class=\"mention\"><strong>@bob</strong></span></p>"
/// );
/// # Ok::<(), carve::api::Error>(())
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct SocialResolvers {
    /// `resolveMention`.
    pub resolve_mention: Option<SocialResolver>,
    /// `resolveTag`.
    pub resolve_tag: Option<SocialResolver>,
    /// A host value passed to the resolvers unchanged and never read.
    pub context: Option<serde_json::Value>,
}

/// The `kind` of a [`SocialRequest`]: which resolver is called.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SocialKind {
    /// `mention`.
    Mention,
    /// `tag`.
    Tag,
}

impl SocialKind {
    /// The string of C2-H-126, `mention` or `tag`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mention => "mention",
            Self::Tag => "tag",
        }
    }
}

/// What a social resolver is called with (C2-H-126).
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct SocialRequest<'a> {
    /// Which resolver is called.
    pub kind: SocialKind,
    /// The name as written, without its sigil.
    pub name: &'a str,
    /// The `context` of [`SocialResolvers`], absent where it has none.
    pub context: Option<&'a serde_json::Value>,
}

/// A host function from a [`SocialRequest`] to a URL, or `None`.
#[derive(Clone)]
pub struct SocialResolver(std::sync::Arc<SocialFn>);

/// The host function of a [`SocialResolver`].
pub type SocialFn = dyn Fn(&SocialRequest<'_>) -> Option<String> + Send + Sync;

impl SocialResolver {
    /// The resolver of a host function.
    pub fn new(
        resolve: impl Fn(&SocialRequest<'_>) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        Self(std::sync::Arc::new(resolve))
    }

    pub(crate) fn call(&self, request: &SocialRequest<'_>) -> Option<String> {
        if is_away() {
            let resolve = std::sync::Arc::clone(&self.0);
            let (kind, name) = (request.kind, request.name.to_string());
            let context = request.context.cloned();
            return on_caller(move || {
                resolve(&SocialRequest {
                    kind,
                    name: &name,
                    context: context.as_ref(),
                })
            });
        }
        crate::resolve::fragment::suspended(|| (self.0)(request))
    }
}

impl std::fmt::Debug for SocialResolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SocialResolver(..)")
    }
}

impl Default for RenderOptions {
    fn default() -> Self {
        let mut opts = Self::parse_defaults();
        opts.labels = crate::labels::Labels::default();
        opts.url_policy = UrlPolicy::default();
        opts
    }
}

impl RenderOptions {
    /// Render settings unused by parsing stay empty until rendering is requested.
    fn parse_defaults() -> Self {
        Self {
            parse_paths: crate::parse_paths::Mode::Keep,
            positions: true,
            heading_ids: HeadingIds::default(),
            mode: Mode::default(),
            symbols: BTreeMap::new(),
            labels: crate::labels::Labels::empty(),
            source_lines: tables::DEFAULT_SOURCE_LINES,
            sections: tables::DEFAULT_SECTIONS,
            smart_typography: tables::DEFAULT_SMART_TYPOGRAPHY,
            roundtrip: tables::DEFAULT_ROUNDTRIP,
            xref_display: false,
            id_prefix: String::new(),
            raw_html: tables::DEFAULT_RAW_HTML,
            url_policy: UrlPolicy::Deny(Vec::new()),
            profile: Profile::default(),
            strict_losses: tables::DEFAULT_STRICT_LOSSES,
            soft_break: SoftBreak::default(),
            allow_losses: Vec::new(),
            max_losses: DEFAULT_MAX_LOSSES,
            heading_shift: 0,
            social: None,
            social_resolvers: None,
            includes: None,
            code_block_renderer: None,
            raw_html_escaped: None,
        }
    }
}

/// C2-H-205: the default of `maxLosses`.
pub const DEFAULT_MAX_LOSSES: usize = 100;

impl RenderOptions {
    /// The parse settings of these options, as a render from source uses them.
    #[must_use]
    pub fn parse_options(&self) -> ParseOptions {
        ParseOptions {
            positions: self.positions,
            heading_ids: self.heading_ids,
            includes: self.includes.clone(),
            profile: self.profile,
        }
    }

    /// C2-H-052: notes that the output holds escaped raw HTML.
    pub(crate) fn note_escaped_raw_html(&self) {
        if let Some(escaped) = &self.raw_html_escaped {
            escaped.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// C2-H-204: whether `code` is an allowed loss.
    #[must_use]
    pub fn allows(&self, code: crate::api::DiagnosticCode) -> bool {
        self.allow_losses.contains(&code)
    }

    /// [`Self::allows`] for a code by its wire spelling.
    pub(crate) fn allows_code(&self, code: &str) -> bool {
        self.allow_losses.iter().any(|c| c.as_str() == code)
    }

    /// A label string (C2-H-125); a key left out keeps its English default.
    #[must_use]
    pub fn label(&self, key: &str) -> &str {
        self.labels.get(key).unwrap_or_default()
    }
}

#[cfg(test)]
mod parse_label_tests {
    use super::{ParseOptions, RenderOptions, UrlPolicy, tables};

    #[test]
    fn parse_keeps_render_labels_empty_and_render_keeps_defaults() {
        let parse = ParseOptions::default().render_options();
        let render = RenderOptions::default();
        for &(key, default) in tables::DEFAULT_LABELS {
            assert_eq!(parse.labels.get(key), Some(""), "{key}");
            assert_eq!(render.labels.get(key), Some(default), "{key}");
        }
        assert_eq!(parse.url_policy, UrlPolicy::Deny(Vec::new()));
        assert_eq!(render.url_policy, UrlPolicy::default());
    }
}
