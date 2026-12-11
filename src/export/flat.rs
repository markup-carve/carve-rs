//! Internal representation of export options at JSON and CLI boundaries.

use super::{Profile, Social, SocialResolvers, UrlPolicy};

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
    /// Refuses with [`super::Error::Export`] instead of returning a result that lost something.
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
    /// Markdown only: the resolvers of `social`, as in [`crate::options::RenderOptions`].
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
            max_losses: crate::options::RenderOptions::default().max_losses,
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
    pub(crate) fn from_render(opts: &crate::options::RenderOptions) -> Self {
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
