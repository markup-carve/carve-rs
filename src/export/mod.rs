//! The exports of a Carve 0.2 tree: Markdown, plain text and text styled
//! with ANSI escape sequences for a terminal. Each format has one call that
//! returns the text and the losses of the run; the writers of the targets
//! `markdown`, `plain` and `ansi` put the same calls behind the writer
//! registry (`carve render --to markdown|plain|ansi`).
//!
//! ```
//! use carve::api::{self, ParseOptions};
//! use carve::export::{self, MarkdownExportOptions, PlainTextExportOptions, AnsiExportOptions};
//!
//! let tree = api::parse("= Notes\n\nSee *this* and </#Notes>.\n", &ParseOptions::default())?;
//! let md = export::to_markdown(&tree, &MarkdownExportOptions::default())?;
//! assert_eq!(md.output, "# Notes\n\nSee **this** and [Notes](#notes).\n");
//! let plain = export::to_plain_text(&tree, &PlainTextExportOptions::default())?;
//! assert_eq!(plain.output, "Notes\n\nSee this and Notes.\n");
//! assert!(export::to_ansi(&tree, &AnsiExportOptions::default())?.output.contains("\x1b[1mthis\x1b[0m"));
//! # Ok::<(), api::Error>(())
//! ```

mod caption_slot;
mod common;
mod definitions;
mod gfm_labels;
mod kinds;
mod list_table;
mod markdown;
mod markdown_autolinks;
mod markdown_carriers;
mod note_labels;
mod notes;
mod order;
mod places;
pub(crate) mod profile;
mod row_results;
mod terminal;
mod text;
mod text_lines;
pub(crate) mod value;

use crate::api::{Error, Tree, WriteOptions, WriteTargetOptions, Writer, WriterResult};
use crate::hash::AddrSet;
use crate::option_names::option_names;
use crate::options::{HeadingIds, Profile, Social, SocialResolvers, UrlPolicy};
use std::cell::LazyCell;
use std::collections::{HashMap, HashSet};

mod target_options;
pub use target_options::{
    AnsiExportOptions, CommonExportOptions, MarkdownExportOptions, PlainTextExportOptions,
};

mod flat;
#[cfg(carve_internal)]
pub use flat::ExportOptions;
#[cfg(not(carve_internal))]
pub(crate) use flat::ExportOptions;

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

option_names!(Target, "target", Markdown => "markdown", Plain => "plain", Ansi => "ansi");

/// C2-H-208: the largest `headingShift`.
const MAX_HEADING_SHIFT: u64 = 5;

/// The targets of the exports, in the order the writer registry lists them.
pub const EXPORT_TARGETS: &[Target] = &[Target::Markdown, Target::Plain, Target::Ansi];

/// The loss codes only the exports report, beside the render-loss codes of
/// the catalog they share with HTML.
pub const EXPORT_LOSS_CODES: &[crate::api::DiagnosticCode] = &[
    crate::api::DiagnosticCode::MarkdownContainerFlattened,
    crate::api::DiagnosticCode::MarkdownCaptionFlattened,
    crate::api::DiagnosticCode::MarkdownAttributesDropped,
    crate::api::DiagnosticCode::FenceTitleDropped,
    crate::api::DiagnosticCode::RawHtmlEscaped,
    crate::api::DiagnosticCode::TableHeaderRowDemoted,
    crate::api::DiagnosticCode::TableHeaderCellDemoted,
    crate::api::DiagnosticCode::ListStyleDropped,
    crate::api::DiagnosticCode::TableSpanFlattened,
    crate::api::DiagnosticCode::RubyFlattened,
    crate::api::DiagnosticCode::EditorialCommentFlattened,
    crate::api::DiagnosticCode::MarkdownAbbreviationDropped,
];

mod sealed {
    pub trait Markdown {}
    pub trait Plain {}
    pub trait Ansi {}
}

macro_rules! export_argument {
    ($name:ident, $marker:ident, $method:ident, $options:ty, $target:expr) => {
        /// A target-specific option reference for an export call.
        pub trait $name: sealed::$marker {
            /// Runs the exporter for this target.
            ///
            /// # Errors
            /// Returns an export or option error.
            #[doc(hidden)]
            fn $method(self, tree: &Tree) -> Result<Exported, Error>;
        }

        impl sealed::$marker for &$options {}
        impl $name for &$options {
            fn $method(self, tree: &Tree) -> Result<Exported, Error> {
                export_to_flat($target, tree, &ExportOptions::from(self))
            }
        }

        #[cfg(carve_internal)]
        impl sealed::$marker for &ExportOptions {}
        #[cfg(carve_internal)]
        impl $name for &ExportOptions {
            fn $method(self, tree: &Tree) -> Result<Exported, Error> {
                export_to_flat($target, tree, self)
            }
        }
    };
}

export_argument!(
    MarkdownExportArgument,
    Markdown,
    export_markdown,
    MarkdownExportOptions,
    Target::Markdown
);
export_argument!(
    PlainTextExportArgument,
    Plain,
    export_plain_text,
    PlainTextExportOptions,
    Target::Plain
);
export_argument!(
    AnsiExportArgument,
    Ansi,
    export_ansi,
    AnsiExportOptions,
    Target::Ansi
);

/// The Markdown (`CommonMark` with GFM tables, task lists, strikethrough and footnotes) of a tree.
///
/// # Errors
///
/// Returns an export or option error.
pub fn to_markdown(tree: &Tree, options: impl MarkdownExportArgument) -> Result<Exported, Error> {
    options.export_markdown(tree)
}

/// The plain text of a tree.
///
/// # Errors
///
/// Returns an export or option error.
pub fn to_plain_text(
    tree: &Tree,
    options: impl PlainTextExportArgument,
) -> Result<Exported, Error> {
    options.export_plain_text(tree)
}

/// The text of a tree styled with ANSI escape sequences for a terminal.
///
/// # Errors
///
/// Returns an export or option error.
pub fn to_ansi(tree: &Tree, options: impl AnsiExportArgument) -> Result<Exported, Error> {
    options.export_ansi(tree)
}

#[cfg(carve_internal)]
#[doc(hidden)]
pub fn to_markdown_with_options(
    tree: &Tree,
    options: &MarkdownExportOptions,
) -> Result<Exported, Error> {
    to_markdown(tree, options)
}
#[cfg(carve_internal)]
#[doc(hidden)]
pub fn to_plain_text_with_options(
    tree: &Tree,
    options: &PlainTextExportOptions,
) -> Result<Exported, Error> {
    to_plain_text(tree, options)
}
#[cfg(carve_internal)]
#[doc(hidden)]
pub fn to_ansi_with_options(tree: &Tree, options: &AnsiExportOptions) -> Result<Exported, Error> {
    to_ansi(tree, options)
}

/// Refuses an option the target does not read, or a value out of range.
pub(crate) fn check_options(target: Target, options: &ExportOptions) -> Result<(), Error> {
    if target != Target::Ansi && options.use_colors.is_some() {
        return Err(Error::unread_option(
            "useColors",
            "the color option applies to ANSI only",
        ));
    }
    if target != Target::Markdown && options.heading_shift.is_some() {
        return Err(Error::unread_option(
            "headingShift",
            format!("the {} export does not read it", target.as_str()),
        ));
    }
    if target != Target::Markdown
        && (options.social.is_some() || options.social_resolvers.is_some())
    {
        return Err(Error::unread_option(
            "social",
            format!("the {} export does not read it", target.as_str()),
        ));
    }
    if target != Target::Markdown && options.roundtrip.is_some() {
        return Err(Error::unread_option(
            "roundtrip",
            format!("the {} export does not read it", target.as_str()),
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

/// Apply the writer registry's roundtrip convention, then check target options.
pub(crate) fn check_write_options(
    target: Target,
    options: &mut ExportOptions,
) -> Result<(), Error> {
    if target != Target::Markdown {
        options.roundtrip = None;
    }
    check_options(target, options)
}

/// C2-H-022, C2-H-131: a resolved tree keeps the heading ids of its parse,
/// so a reference resolves where its HTML resolves it (carve#7148). Those ids
/// predate snippet expansion, so a tree with snippet uses regenerates them
/// under the value it was resolved with while its ids still carry it
/// (carve#7175); otherwise an id that fits several values takes the first.
/// The parse gave no id to the headings of a note that only the caption of a
/// claimed list table refers to (C2-X-032), so those take one here.
/// The second value holds the kept ids.
fn export_heading_ids(
    doc: &crate::ast::Document<'_>,
    resolved: Option<HeadingIds>,
) -> (HeadingIds, Option<crate::resolve::ParseIds>) {
    if !doc
        .stages
        .is_some_and(|s| s.contains(&"referenceResolution"))
    {
        return (HeadingIds::KeepCase, None);
    }
    let mut headings = Vec::new();
    collect_headings(doc.children, &mut headings, 1);
    headings.retain(|(_, h)| h.attrs.and_then(|a| a.id).is_none());
    let mut unreached: AddrSet<usize> = headings
        .iter()
        .filter_map(|(at, h)| h.generated_id.is_none().then_some(*at))
        .collect();
    if !unreached.is_empty() {
        if caption_slot::refers_to_note(doc) {
            let reached = caption_slot::reached_headings(doc);
            unreached.retain(|at| !reached.contains(at));
        } else {
            unreached.clear();
        }
    }
    if crate::snippet::expand::holds_use(doc.children) {
        return (parse_heading_ids(&headings, &unreached, resolved), None);
    }
    let missing = if unreached.is_empty() {
        HeadingIds::Off
    } else {
        parse_heading_ids(&headings, &unreached, resolved)
    };
    let kept = headings
        .iter()
        .filter_map(|(at, h)| h.generated_id.map(|id| (*at, id.to_string())))
        .collect();
    let ids = crate::resolve::ParseIds {
        kept,
        missing,
        unreached,
    };
    (HeadingIds::KeepCase, Some(ids))
}

/// The value the parse resolved a tree with, as far as its headings without an authored id tell. The parse did not reach
/// those in `unreached`.
fn parse_heading_ids(
    unnamed: &[(usize, &crate::ast::Heading<'_>)],
    unreached: &AddrSet<usize>,
    resolved: Option<HeadingIds>,
) -> HeadingIds {
    if unnamed.is_empty() {
        return HeadingIds::KeepCase;
    }
    if unnamed.iter().all(|(_, h)| h.generated_id.is_none()) {
        if unreached.is_empty() {
            return HeadingIds::Off;
        }
        // With `off`, a heading that the parse reached lacks its id too.
        return resolved.unwrap_or(if unreached.len() < unnamed.len() {
            HeadingIds::Off
        } else {
            HeadingIds::KeepCase
        });
    }
    let carries = |mode: HeadingIds| {
        unnamed.iter().all(|(_, h)| {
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
        return mode;
    }
    let modes = [
        HeadingIds::KeepCase,
        HeadingIds::Lower,
        HeadingIds::Ascii,
        HeadingIds::AsciiLower,
        HeadingIds::AsciiStrict,
        HeadingIds::AsciiStrictLower,
    ];
    modes
        .into_iter()
        .find(|m| carries(*m))
        .unwrap_or(HeadingIds::KeepCase)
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
#[cfg(carve_internal)]
#[doc(hidden)]
pub fn export_to(target: Target, tree: &Tree, options: &ExportOptions) -> Result<Exported, Error> {
    export_to_flat(target, tree, options)
}

pub(crate) fn export_to_flat(
    target: Target,
    tree: &Tree,
    options: &ExportOptions,
) -> Result<Exported, Error> {
    check_options(target, options)?;
    tree.on_its_stack(|| export_checked(target, tree, options))
}

fn export_checked(target: Target, tree: &Tree, options: &ExportOptions) -> Result<Exported, Error> {
    let glyphs = options.glyphs();
    let arena = crate::Arena::new();
    let Resolved {
        mut doc,
        xref_text,
        expansion_diagnostics,
        snippets: _snippets,
    } = resolved(
        tree,
        &arena,
        options,
        glyphs.as_ref(),
        crate::options::RenderOptions::default(),
    );
    let notes = profile::admits_inline(options.profile, "footnote_ref");
    let labeled = note_labels::apply(&mut doc, target == Target::Markdown, notes, &arena);
    let mut value = crate::export_tree_value(&doc).map_err(|e| Error::Write {
        target: target.as_str().into(),
        message: e.to_string(),
        diagnostics: Vec::new(),
    })?;
    let targets = LazyCell::new(|| reference_targets(&doc));
    let applied = profile::apply(
        &mut value,
        options.profile,
        profile::Text {
            xrefs: &xref_text,
            smart: options.smart_typography,
            quotes: glyphs.as_ref(),
            heading_shift: 0,
        },
        &options.url_policy,
        profile::Scope::Export {
            target,
            labeled: labeled.is_some(),
        },
        &targets,
    );
    let made = typed_arena::Arena::new();
    let mut x = common::Exporter::new(target, &value, &made, xref_text, options);
    x.live_notes = applied.live_notes;
    x.labeled = labeled;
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
    diagnostics.extend(x.diagnostics(applied.losses));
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

/// The headings, which only the profiles that refuse one ask for, and the link definitions of `doc`.
fn reference_targets(doc: &crate::ast::Document<'_>) -> profile::Targets {
    use crate::ast::Node;
    let wanted = |n: &Node<'_>| matches!(n, Node::Heading(_) | Node::LinkReferenceDefinition(_));
    let mut targets = profile::Targets {
        hidden: HashSet::new(),
        defined: HashSet::new(),
    };
    for node in crate::resolve::nodes_where(doc.children, wanted) {
        if let Node::LinkReferenceDefinition(definition) = node {
            targets.defined.insert(definition.key.to_string());
        } else if let Some(id) = crate::html::heading_id(node) {
            targets.hidden.insert(id.to_string());
        }
    }
    targets
}

/// A resolved copy of `tree` in `arena` with the text of each
/// cross-reference target. The guard keeps the snippet expansion budget for
/// the rest of the export.
struct Resolved<'a> {
    doc: crate::ast::Document<'a>,
    xref_text: HashMap<String, String>,
    expansion_diagnostics: Vec<crate::diagnostic::Diagnostic>,
    snippets: Option<crate::snippet::expand::Guard>,
}

fn resolved<'a>(
    tree: &Tree,
    arena: &'a crate::Arena,
    options: &ExportOptions,
    glyphs: Option<&crate::resolve::plain::QuoteGlyphs>,
    base: crate::options::RenderOptions,
) -> Resolved<'a> {
    // The tree is resolved again on a copy, as a render does: a supplied tree's results are no input.
    let mut doc = tree.document().in_arena_deep(arena);
    let shift = options.heading_shift.unwrap_or(0);
    crate::heading_shift::apply(doc.children, shift);
    let (heading_ids, parse_ids) = export_heading_ids(&doc, tree.resolved_heading_ids());
    let resolve_opts = crate::options::RenderOptions {
        heading_ids,
        ..base
    };
    let mut expansion_diagnostics = Vec::new();
    let snippets = crate::expand_tree(&mut doc, &resolve_opts, arena, &mut expansion_diagnostics);
    let text_quotes = options.smart_typography.then_some(glyphs).flatten();
    let xref_text =
        crate::resolve::plain::with_text_typography(options.smart_typography, text_quotes, || {
            caption_slot::resolved_with(&mut doc, arena, |doc| {
                let _ = crate::resolve::with_parse_ids(parse_ids, || {
                    crate::resolve_tree_unflattened(doc, &resolve_opts, arena)
                });
                let smart = options.smart_typography;
                crate::html::xref_targets_with_quotes(doc, &resolve_opts, glyphs, smart)
                    .into_iter()
                    .collect()
            })
        });
    Resolved {
        doc,
        xref_text,
        expansion_diagnostics,
        snippets,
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
/// by default. [`crate::api::Carve::write_to`] hands it target-specific
/// options; [`Writer::write`] with default tree options keeps every loss.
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
        self.target.as_str()
    }

    fn write(&self, tree: &Tree, opts: &WriteOptions) -> Result<WriterResult, Error> {
        if !opts.is_default() {
            return Err(Error::unread_option(
                "options",
                "export does not read tree writer settings",
            ));
        }
        // The registry writers keep every loss, as the command line does.
        let options = ExportOptions::from_render(&crate::options::RenderOptions::default());
        export_to_flat(self.target, tree, &options).map(|result| WriterResult {
            output: result.output,
            diagnostics: result.diagnostics,
            suppressed_diagnostics: result.suppressed_diagnostics,
        })
    }

    fn write_with(&self, tree: &Tree, opts: WriteTargetOptions<'_>) -> Result<WriterResult, Error> {
        let exported = match opts {
            WriteTargetOptions::Markdown(options) if self.target == Target::Markdown => {
                export_to_flat(self.target, tree, &ExportOptions::from(options))?
            }
            WriteTargetOptions::Plain(options) if self.target == Target::Plain => {
                export_to_flat(self.target, tree, &ExportOptions::from(options))?
            }
            WriteTargetOptions::Ansi(options) if self.target == Target::Ansi => {
                export_to_flat(self.target, tree, &ExportOptions::from(options))?
            }
            #[cfg(carve_internal)]
            WriteTargetOptions::Export(options) => export_to_flat(self.target, tree, options)?,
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
            WriteTargetOptions::Markdown(_)
            | WriteTargetOptions::Plain(_)
            | WriteTargetOptions::Ansi(_) => {
                return Err(Error::option(
                    "options",
                    "export options do not match the target",
                ));
            }
        };
        Ok(WriterResult {
            output: exported.output,
            diagnostics: exported.diagnostics,
            suppressed_diagnostics: exported.suppressed_diagnostics,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snippet::expand::{Limits, with_limits};

    fn tree(source: &str) -> Result<Tree, Error> {
        crate::api::parse(source, &crate::api::ParseOptions::default())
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
                || export_to_flat(target, &tree, &ExportOptions::default()),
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
