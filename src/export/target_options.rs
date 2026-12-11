//! Options scoped to the output target.

use super::ExportOptions;
use crate::api::extensions::QuoteGlyphs;
use crate::options::{Profile, Social, SocialResolvers, UrlPolicy};
use std::borrow::Cow;

impl<'a> From<&'a ExportOptions> for Cow<'a, ExportOptions> {
    fn from(options: &'a ExportOptions) -> Self {
        Self::Borrowed(options)
    }
}

/// Settings shared by every export target.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct CommonExportOptions {
    /// Writes smart punctuation glyphs.
    pub smart_typography: bool,
    /// Host quote glyphs, when supplied.
    pub quote_glyphs: Option<QuoteGlyphs>,
    /// Refuses a lossy export.
    pub strict_losses: bool,
    /// Allowed and denied link schemes.
    pub url_policy: UrlPolicy,
    /// Render profile for the export.
    pub profile: Profile,
    /// Maximum loss entries retained.
    pub max_losses: usize,
}

impl Default for CommonExportOptions {
    fn default() -> Self {
        let defaults = ExportOptions::default();
        Self {
            smart_typography: defaults.smart_typography,
            quote_glyphs: defaults.quote_glyphs,
            strict_losses: defaults.strict_losses,
            url_policy: defaults.url_policy,
            profile: defaults.profile,
            max_losses: defaults.max_losses,
        }
    }
}

impl CommonExportOptions {
    fn into_flat(self) -> ExportOptions {
        ExportOptions {
            smart_typography: self.smart_typography,
            quote_glyphs: self.quote_glyphs,
            strict_losses: self.strict_losses,
            url_policy: self.url_policy,
            profile: self.profile,
            max_losses: self.max_losses,
            ..ExportOptions::default()
        }
    }
}

/// Options read by the Markdown exporter.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct MarkdownExportOptions {
    /// Options shared with other targets.
    pub common: CommonExportOptions,
    /// Heading level shift, from zero to five.
    pub heading_shift: Option<u8>,
    /// Social link settings.
    pub social: Option<Social>,
    /// Social URL resolvers.
    pub social_resolvers: Option<SocialResolvers>,
    /// Include roundtrip carriers.
    pub roundtrip: Option<bool>,
}

impl From<&MarkdownExportOptions> for ExportOptions {
    fn from(options: &MarkdownExportOptions) -> Self {
        let mut flat = options.common.clone().into_flat();
        flat.heading_shift = options.heading_shift;
        flat.social.clone_from(&options.social);
        flat.social_resolvers.clone_from(&options.social_resolvers);
        flat.roundtrip = options.roundtrip;
        flat
    }
}

impl<'a> From<&'a MarkdownExportOptions> for Cow<'a, ExportOptions> {
    fn from(options: &'a MarkdownExportOptions) -> Self {
        Self::Owned(ExportOptions::from(options))
    }
}

/// Options read by the plain-text exporter.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct PlainTextExportOptions {
    /// Options shared with other targets.
    pub common: CommonExportOptions,
}

impl From<&PlainTextExportOptions> for ExportOptions {
    fn from(options: &PlainTextExportOptions) -> Self {
        options.common.clone().into_flat()
    }
}

impl<'a> From<&'a PlainTextExportOptions> for Cow<'a, ExportOptions> {
    fn from(options: &'a PlainTextExportOptions) -> Self {
        Self::Owned(ExportOptions::from(options))
    }
}

/// Options read by the ANSI exporter.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct AnsiExportOptions {
    /// Options shared with other targets.
    pub common: CommonExportOptions,
    /// Whether to include terminal colors and style sequences.
    pub use_colors: Option<bool>,
}

impl From<&AnsiExportOptions> for ExportOptions {
    fn from(options: &AnsiExportOptions) -> Self {
        let mut flat = options.common.clone().into_flat();
        flat.use_colors = options.use_colors;
        flat
    }
}

impl<'a> From<&'a AnsiExportOptions> for Cow<'a, ExportOptions> {
    fn from(options: &'a AnsiExportOptions) -> Self {
        Self::Owned(ExportOptions::from(options))
    }
}
