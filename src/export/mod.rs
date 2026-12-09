//! The exports of a Carve 0.2 tree: Markdown, plain text and text styled
//! with ANSI escape sequences for a terminal. Each format has one call that
//! returns the text and the losses of the run; the writers of the targets
//! `markdown`, `plain` and `ansi` put the same calls behind the writer
//! registry (`carve render --to markdown|plain|ansi`).
//!
//! ```
//! use carve::api::{self, Options};
//! use carve::export::{self, ExportOptions};
//!
//! let tree = api::parse("= Notes\n\nSee *this* and </#Notes>.\n", &Options::default())?;
//! let md = export::to_markdown(&tree, &ExportOptions::default())?;
//! assert_eq!(md.output, "# Notes\n\nSee **this** and [Notes](#notes).\n");
//! let plain = export::to_plain_text(&tree, &ExportOptions::default())?;
//! assert_eq!(plain.output, "Notes\n\nSee this and Notes.\n");
//! assert!(export::to_ansi(&tree, &ExportOptions::default())?.output.contains("\x1b[1mthis\x1b[0m"));
//! # Ok::<(), api::Error>(())
//! ```

mod common;
mod list_table;
mod markdown;
mod markdown_autolinks;
mod markdown_carriers;
mod profile;
mod terminal;
mod text;
pub(crate) mod value;

use crate::api::{Error, Tree, WriteOptions, WriteTargetOptions, Writer, Written};
use crate::options::{HeadingIds, Profile, Social, SocialResolvers, UrlPolicy};
use std::collections::HashMap;

/// The options every export reads.
#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)] // independent export options
#[non_exhaustive]
pub struct ExportOptions {
    /// Writes the glyph of smart punctuation (the default), or the characters as typed when false.
    pub smart_typography: bool,
    /// The quote glyphs of smart punctuation; `None` takes those of the
    /// host's `carve.smartQuotes`, else the glyph of the tree (C2-X-075).
    pub quote_glyphs: Option<crate::api::extensions::QuoteGlyphs>,
    /// Refuses with [`Error::Export`] instead of returning a result that lost something.
    pub strict_losses: bool,
    /// The schemes a link or an image may use; a denied destination is written empty and reported.
    pub url_policy: UrlPolicy,
    /// Markdown only: `headingShift` (C2-H-209), 0 to 5, a level above 6
    /// written as 6. `None` is no shift; plain text and ANSI refuse any value,
    /// 0 included. The target-only fields are all `Option`: `None` is "not given".
    pub heading_shift: Option<u8>,
    /// Degrades constructs outside this render profile in every export target.
    pub profile: Profile,
    /// ANSI only: `Some(false)` keeps terminal layout without SGR color and
    /// style sequences; `None` writes them. The other targets refuse any value.
    pub use_colors: Option<bool>,
    /// Markdown only (C2-H-126): a mention or a tag `social` gives a URL for
    /// is written as a link; plain text and ANSI refuse it.
    pub social: Option<Social>,
    /// Markdown only: the resolvers of `social`, as in [`crate::options::Options`].
    pub social_resolvers: Option<SocialResolvers>,
    /// The losses the record keeps, 100 by default; the rest are only
    /// counted (C2-H-205, carve-js#5834). The output does not change.
    pub max_losses: usize,
    /// Markdown only: `Some(true)` carries flattened Carve containers in
    /// comments for GFM reimport. The other targets refuse any value.
    pub roundtrip: Option<bool>,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            smart_typography: true,
            quote_glyphs: None,
            strict_losses: false,
            url_policy: UrlPolicy::default(),
            heading_shift: None,
            profile: Profile::Full,
            use_colors: None,
            social: None,
            social_resolvers: None,
            max_losses: crate::options::Options::default().max_losses,
            roundtrip: None,
        }
    }
}

impl ExportOptions {
    /// The quote glyphs with the apostrophe resolved.
    pub(crate) fn glyphs(&self) -> Option<crate::resolve::plain::QuoteGlyphs> {
        self.quote_glyphs
            .as_ref()
            .map(crate::api::extensions::QuoteGlyphs::row)
    }

    /// The export options of the render options the command line and the
    /// JSON calls receive. A target-only setting stays given, so a target
    /// that does not read it refuses it. They keep every loss: the command
    /// line caps them after its allow list.
    pub(crate) fn from_render(opts: &crate::options::Options) -> Self {
        Self {
            smart_typography: opts.smart_typography,
            quote_glyphs: None,
            strict_losses: opts.strict_losses,
            url_policy: opts.url_policy.clone(),
            heading_shift: (opts.heading_shift != 0).then_some(opts.heading_shift),
            profile: opts.profile,
            use_colors: None,
            social: opts.social.clone(),
            social_resolvers: opts.social_resolvers.clone(),
            max_losses: usize::MAX,
            roundtrip: opts.roundtrip.then_some(true),
        }
    }
}

/// An export with its loss record: `diagnostics` keeps the first
/// `max_losses` losses and `suppressed_diagnostics` counts the rest (C2-H-205).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Exported {
    /// The written output.
    pub output: String,
    /// Diagnostics emitted by this operation.
    pub diagnostics: Vec<crate::api::Entry>,
    /// The number of diagnostics omitted by the configured cap.
    pub suppressed_diagnostics: usize,
}

/// An export target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Target {
    /// Selects the `Markdown` form.
    Markdown,
    /// Selects the `Plain` form.
    Plain,
    /// Selects the `Ansi` form.
    Ansi,
}

impl Target {
    /// The target name on the writer registry.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Markdown => "markdown",
            Self::Plain => "plain",
            Self::Ansi => "ansi",
        }
    }

    /// The target of a name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        EXPORT_TARGETS.iter().copied().find(|t| t.name() == name)
    }
}

/// C2-H-208: the largest `headingShift`.
const MAX_HEADING_SHIFT: u64 = 5;

/// The targets of the exports, in the order the writer registry lists them.
pub const EXPORT_TARGETS: &[Target] = &[Target::Markdown, Target::Plain, Target::Ansi];

/// The loss codes only the exports report, beside the render-loss codes of
/// the catalog they share with HTML.
pub const EXPORT_LOSS_CODES: &[&str] = &[
    "markdown-container-flattened",
    "markdown-caption-flattened",
    "markdown-attributes-dropped",
    "fence-title-dropped",
    "raw-html-escaped",
    "table-header-row-demoted",
    "table-header-cell-demoted",
    "list-style-dropped",
    "table-span-flattened",
    "ruby-flattened",
    "editorial-comment-flattened",
];

/// The Markdown (`CommonMark` with GFM tables, task lists, strikethrough and footnotes) of a tree.
///
/// # Errors
///
/// As [`export_to`].
pub fn to_markdown(tree: &Tree, options: &ExportOptions) -> Result<Exported, Error> {
    export_to(Target::Markdown, tree, options)
}

/// The plain text of a tree.
///
/// # Errors
///
/// As [`export_to`].
pub fn to_plain_text(tree: &Tree, options: &ExportOptions) -> Result<Exported, Error> {
    export_to(Target::Plain, tree, options)
}

/// The text of a tree styled with ANSI escape sequences for a terminal.
///
/// # Errors
///
/// As [`export_to`].
pub fn to_ansi(tree: &Tree, options: &ExportOptions) -> Result<Exported, Error> {
    export_to(Target::Ansi, tree, options)
}

/// Refuses an option the target does not read, or a value out of range.
fn check_options(target: Target, options: &ExportOptions) -> Result<(), Error> {
    if target != Target::Ansi && options.use_colors.is_some() {
        return Err(Error::unread_option(
            "useColors",
            "the color option applies to ANSI only",
        ));
    }
    if target != Target::Markdown && options.heading_shift.is_some() {
        return Err(Error::unread_option(
            "headingShift",
            format!("the {} export does not read it", target.name()),
        ));
    }
    if target != Target::Markdown
        && (options.social.is_some() || options.social_resolvers.is_some())
    {
        return Err(Error::unread_option(
            "social",
            format!("the {} export does not read it", target.name()),
        ));
    }
    if target != Target::Markdown && options.roundtrip.is_some() {
        return Err(Error::unread_option(
            "roundtrip",
            format!("the {} export does not read it", target.name()),
        ));
    }
    if options
        .heading_shift
        .is_some_and(|n| u64::from(n) > MAX_HEADING_SHIFT)
    {
        return Err(Error::option(
            "headingShift",
            "the value is not a count from 0 to 5",
        ));
    }
    Ok(())
}

/// C2-H-022, C2-H-131: a resolved tree keeps the heading ids of its parse,
/// so a reference resolves where its HTML resolves it (carve#7148). Those ids
/// predate snippet expansion, so a tree with snippet uses regenerates them
/// under the value it was resolved with while its ids still carry it
/// (carve#7175); otherwise an id that fits several values takes the first.
/// The second value holds the kept ids by heading address.
fn export_heading_ids(
    doc: &crate::ast::Document<'_>,
    resolved: Option<HeadingIds>,
) -> (HeadingIds, Option<HashMap<usize, String>>) {
    if !doc
        .stages
        .is_some_and(|s| s.contains(&"referenceResolution"))
    {
        return (HeadingIds::KeepCase, None);
    }
    let mut headings = Vec::new();
    collect_headings(doc.children, &mut headings, 1);
    if !crate::snippet::expand::holds_use(doc.children) {
        let kept = headings
            .iter()
            .filter(|(_, h)| h.attrs.and_then(|a| a.id).is_none())
            .filter_map(|(at, h)| h.generated_id.map(|id| (*at, id.to_string())))
            .collect();
        return (HeadingIds::KeepCase, Some(kept));
    }
    let unnamed: Vec<_> = headings
        .iter()
        .map(|(_, h)| h)
        .filter(|h| h.attrs.and_then(|a| a.id).is_none())
        .collect();
    if unnamed.is_empty() {
        return (HeadingIds::KeepCase, None);
    }
    if unnamed.iter().all(|h| h.generated_id.is_none()) {
        return (HeadingIds::Off, None);
    }
    let carries = |mode: HeadingIds| {
        unnamed.iter().all(|h| {
            h.generated_id.is_none_or(|id| {
                carries_slug(
                    id,
                    &crate::resolve::slug::slug(&crate::resolve::plain::text_of(h.children), mode),
                )
            })
        })
    };
    // A tree edited after its resolve may no longer carry the value it was resolved with.
    if let Some(mode) = resolved.filter(|m| *m != HeadingIds::Off && carries(*m)) {
        return (mode, None);
    }
    let modes = [
        HeadingIds::KeepCase,
        HeadingIds::Lower,
        HeadingIds::Ascii,
        HeadingIds::AsciiLower,
        HeadingIds::AsciiStrict,
        HeadingIds::AsciiStrictLower,
    ];
    (
        modes
            .into_iter()
            .find(|m| carries(*m))
            .unwrap_or(HeadingIds::KeepCase),
        None,
    )
}

/// Whether `id` is `slug`, or `slug` with the suffix of C2-H-024.
fn carries_slug(id: &str, slug: &str) -> bool {
    id == slug
        || id
            .strip_prefix(slug)
            .and_then(|rest| rest.strip_prefix('-'))
            .is_some_and(|n| {
                n.starts_with(|c: char| ('1'..='9').contains(&c))
                    && n.bytes().all(|b| b.is_ascii_digit())
            })
}

/// Every heading of the tree with its address, in walk order.
fn collect_headings<'r, 'a>(
    nodes: &'r [crate::ast::Node<'a>],
    out: &mut Vec<(usize, &'r crate::ast::Heading<'a>)>,
    depth: usize,
) {
    if depth > crate::resolve::WALK_CAP {
        return;
    }
    for n in nodes {
        if let crate::ast::Node::Heading(h) = n {
            out.push((crate::resolve::order::addr(n), h));
        }
        for child in crate::resolve::order::slots(n) {
            collect_headings(std::slice::from_ref(child), out, depth + 1);
        }
    }
}

/// The export of `tree` for `target`, with the count of the losses past
/// `max_losses`. A free call has no host: the quote glyphs of a registered
/// `carve.smartQuotes` apply through [`crate::api::Carve::write_to`], or
/// through `quote_glyphs` here.
///
/// # Errors
///
/// [`Error::Option`] for an option the target does not read, a value out of
/// range, or a supplied tree nested too deep; under `strict_losses` where the
/// run lost something, [`Error::Export`], which keeps the first losses and
/// the count of the others.
pub fn export_to(target: Target, tree: &Tree, options: &ExportOptions) -> Result<Exported, Error> {
    check_options(target, options)?;
    let glyphs = options.glyphs();
    let (mut value, xref_text, expansion_diagnostics, _snippets) =
        resolved_view(tree, options, glyphs.as_ref()).map_err(|e| Error::Write {
            target: target.name().into(),
            message: e.to_string(),
            diagnostics: Vec::new(),
        })?;
    let applied = profile::apply(
        &mut value,
        options.profile,
        profile::Text {
            xrefs: &xref_text,
            smart: options.smart_typography,
            quotes: glyphs.as_ref(),
        },
        &options.url_policy,
    );
    let profile_diagnostics = applied.diagnostics;
    let mut x = common::Exporter::new(target, &value, xref_text, options);
    x.live_notes = applied.live_notes;
    x.origins = applied.origins;
    if tree.json_source_len().is_some() {
        x.derived_limit = common::derived_budget(&value, tree.json_source_len());
        x.derived_left = x.derived_limit;
    }
    if let Some(budget) = crate::snippet::expand::with_side(|side| side.and_then(|s| s.budget)) {
        x.derived_left = budget.left;
        x.derived_reported = budget.reported;
        x.derived_limit = budget.bytes;
    }
    let output = match target {
        Target::Markdown => markdown::export_markdown(&mut x, options.roundtrip == Some(true))?,
        Target::Plain => text::export_text(&mut x, false, true)?,
        Target::Ansi => text::export_text(&mut x, true, options.use_colors != Some(false))?,
    };
    let mut diagnostics: Vec<_> = expansion_diagnostics
        .iter()
        .map(crate::api::Entry::from)
        .collect();
    diagnostics.extend(profile_diagnostics);
    diagnostics.extend(x.diagnostics());
    let lost = !diagnostics.is_empty();
    let suppressed_diagnostics = cap_losses(&mut diagnostics, options.max_losses);
    if options.strict_losses && lost {
        return Err(Error::Export {
            diagnostics,
            suppressed_diagnostics,
        });
    }
    Ok(Exported {
        output,
        diagnostics,
        suppressed_diagnostics,
    })
}

/// The tree value an export writes and the text of each cross-reference
/// target, from a resolved copy of `tree`. The guard keeps the snippet
/// expansion budget for the rest of the export.
type ResolvedView = (
    serde_json::Value,
    HashMap<String, String>,
    Vec<crate::diagnostic::Diagnostic>,
    Option<crate::snippet::expand::Guard>,
);

fn resolved_view(
    tree: &Tree,
    options: &ExportOptions,
    glyphs: Option<&crate::resolve::plain::QuoteGlyphs>,
) -> Result<ResolvedView, serde_json::Error> {
    // The tree is resolved again on a copy, as a render does: a supplied tree's results are no input.
    let arena = crate::Arena::new();
    let mut doc = tree.document().in_arena(&arena);
    let shift = options.heading_shift.unwrap_or(0);
    crate::heading_shift::apply(doc.children, shift);
    let (heading_ids, parse_ids) = export_heading_ids(&doc, tree.resolved_heading_ids());
    let resolve_opts = crate::options::Options {
        heading_ids,
        ..crate::options::Options::default()
    };
    let mut expansion_diagnostics = Vec::new();
    let snippets = crate::expand_tree(&mut doc, &resolve_opts, &arena, &mut expansion_diagnostics);
    let text_quotes = options.smart_typography.then_some(glyphs).flatten();
    let xref_text =
        crate::resolve::plain::with_text_typography(options.smart_typography, text_quotes, || {
            let _ = crate::resolve::with_parse_ids(parse_ids, || {
                crate::resolve_tree_unflattened(&mut doc, &resolve_opts, &arena)
            });
            crate::html::xref_targets_with_quotes(
                &doc,
                &resolve_opts,
                glyphs,
                options.smart_typography,
            )
            .into_iter()
            .collect()
        });
    let value = crate::export_tree_value(&doc)?;
    Ok((value, xref_text, expansion_diagnostics, snippets))
}

/// Degrades the blocks of `value`, the tree value of `source`, that
/// `opts.profile` writes as paragraphs (C2-H-165), leaving inline nodes to
/// the render.
pub(crate) fn degrade_profile_blocks(
    value: &mut serde_json::Value,
    source: &Tree,
    opts: &crate::options::Options,
    quotes: Option<&crate::resolve::plain::QuoteGlyphs>,
) {
    let xrefs = if holds_type(value, "xref", 0) {
        resolved_view(source, &ExportOptions::from_render(opts), quotes)
            .map(|view| view.1)
            .unwrap_or_default()
    } else {
        HashMap::new()
    };
    profile::filtered(
        value,
        opts.profile,
        profile::Text {
            xrefs: &xrefs,
            smart: opts.smart_typography,
            quotes,
        },
        &opts.url_policy,
        true,
    );
}

fn holds_type(node: &serde_json::Value, kind: &str, depth: usize) -> bool {
    use serde_json::Value;
    if depth > crate::resolve::WALK_CAP {
        return false;
    }
    match node {
        Value::Array(items) => items.iter().any(|item| holds_type(item, kind, depth + 1)),
        Value::Object(map) => map.iter().any(|(key, value)| {
            (key == "type" && value.as_str() == Some(kind))
                || (key != "pos" && holds_type(value, kind, depth + 1))
        }),
        _ => false,
    }
}

/// C2-H-205: keeps the first `max` losses and returns how many it dropped.
fn cap_losses(diagnostics: &mut Vec<crate::api::Entry>, max: usize) -> usize {
    let mut kept = 0usize;
    let before = diagnostics.len();
    diagnostics.retain(|e| {
        if e.channel != "render-loss" {
            return true;
        }
        kept += 1;
        kept <= max
    });
    before - diagnostics.len()
}

/// The writer of one export target, registered on [`crate::api::Writers`]
/// by default. [`crate::api::Carve::write_to`] hands it the caller's
/// [`ExportOptions`]; [`Writer::write`] with default tree options keeps every loss.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct ExportWriter {
    target: Target,
}

impl ExportWriter {
    /// The writer of `target`.
    #[must_use]
    pub const fn new(target: Target) -> Self {
        Self { target }
    }

    /// The export target this writer writes.
    #[must_use]
    pub const fn export_target(&self) -> Target {
        self.target
    }
}

impl Writer for ExportWriter {
    fn target(&self) -> &str {
        self.target.name()
    }

    fn write(&self, tree: &Tree, opts: &WriteOptions) -> Result<Written, Error> {
        if !opts.is_default() {
            return Err(Error::unread_option(
                "options",
                "export does not read tree writer settings",
            ));
        }
        // The registry writers keep every loss, as the command line does.
        let options = ExportOptions::from_render(&crate::options::Options::default());
        self.write_with(tree, WriteTargetOptions::Export(&options))
    }

    fn write_with(&self, tree: &Tree, opts: WriteTargetOptions<'_>) -> Result<Written, Error> {
        let exported = match opts {
            WriteTargetOptions::Export(options) => export_to(self.target, tree, options)?,
            WriteTargetOptions::Tree(_) => {
                return Err(Error::unread_option(
                    "options",
                    "export does not read tree writer settings",
                ));
            }
            WriteTargetOptions::Html(_) => {
                return Err(Error::option(
                    "options",
                    "HTML options do not apply to export",
                ));
            }
        };
        Ok(Written {
            output: exported.output,
            diagnostics: exported.diagnostics,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snippet::expand::{Limits, with_limits};

    fn tree(source: &str) -> Result<Tree, Error> {
        crate::api::parse(source, &crate::api::Options::default())
    }

    #[test]
    fn snippet_copies_and_later_export_text_share_one_derived_budget() -> Result<(), Error> {
        let tree = tree("{$v}: X\n\n{{ $v }} [a]{abbr=Long}\n")?;
        let result = with_limits(
            Limits {
                derived: Some(40),
                ..Default::default()
            },
            || to_markdown(&tree, &ExportOptions::default()),
        )?;
        assert_eq!(result.output, "X a\n");
        assert_eq!(result.diagnostics.len(), 1);
        assert_eq!(
            result.diagnostics.first().map(|d| d.code.as_str()),
            Some("derived-text-budget")
        );

        let refused = with_limits(
            Limits {
                derived: Some(36),
                ..Default::default()
            },
            || to_markdown(&tree, &ExportOptions::default()),
        )?;
        assert_eq!(refused.output, "{{ $v }} <abbr title=\"Long\">a</abbr>\n");
        assert_eq!(refused.diagnostics.len(), 1);
        assert_eq!(
            refused.diagnostics.first().map(|d| d.code.as_str()),
            Some("derived-text-budget")
        );
        Ok(())
    }

    #[test]
    fn plain_and_ansi_keep_an_expansion_budget_finding_through_their_second_pass()
    -> Result<(), Error> {
        let tree = tree("{$v}: X\n\n{{ $v }} HTML\n\n*[HTML]: Hyper\n")?;
        for target in [Target::Plain, Target::Ansi] {
            let result = with_limits(
                Limits {
                    derived: Some(36),
                    ..Default::default()
                },
                || export_to(target, &tree, &ExportOptions::default()),
            )?;
            assert_eq!(result.diagnostics.len(), 1, "{target:?}");
            assert_eq!(
                result.diagnostics.first().map(|d| d.code.as_str()),
                Some("derived-text-budget")
            );
        }
        Ok(())
    }
}
