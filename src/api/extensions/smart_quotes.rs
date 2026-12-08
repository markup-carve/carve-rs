//! `smartQuotes`: locale quote glyphs for smart typography; the
//! `smartTypography` option still turns it on.

use super::{Bundle, HostFields, declaration};
use crate::api::Extension;

/// Open and close double, then open and close single quote.
pub(crate) type QuoteCharacters = [&'static str; 4];

const ENGLISH: QuoteCharacters = ["\u{201c}", "\u{201d}", "\u{2018}", "\u{2019}"];

/// The locale table, in the carve-js order.
const SMART_QUOTE_LOCALES: &[(&str, QuoteCharacters)] = &[
    ("en", ["\u{201c}", "\u{201d}", "\u{2018}", "\u{2019}"]),
    ("de", ["\u{201e}", "\u{201c}", "\u{201a}", "\u{2018}"]),
    ("de-CH", ["\u{ab}", "\u{bb}", "\u{2039}", "\u{203a}"]),
    (
        "fr",
        [
            "\u{ab}\u{a0}",
            "\u{a0}\u{bb}",
            "\u{2039}\u{a0}",
            "\u{a0}\u{203a}",
        ],
    ),
    ("pl", ["\u{201e}", "\u{201d}", "\u{201a}", "\u{2019}"]),
    ("ru", ["\u{ab}", "\u{bb}", "\u{201e}", "\u{201c}"]),
    ("ja", ["\u{300c}", "\u{300d}", "\u{300e}", "\u{300f}"]),
    ("zh", ["\u{300c}", "\u{300d}", "\u{300e}", "\u{300f}"]),
    ("sv", ["\u{201d}", "\u{201d}", "\u{2019}", "\u{2019}"]),
    ("da", ["\u{201e}", "\u{201c}", "\u{201a}", "\u{2018}"]),
    ("fi", ["\u{201d}", "\u{201d}", "\u{2019}", "\u{2019}"]),
    ("cs", ["\u{201e}", "\u{201c}", "\u{201a}", "\u{2018}"]),
    ("hu", ["\u{201e}", "\u{201d}", "\u{201a}", "\u{2019}"]),
    ("it", ["\u{ab}", "\u{bb}", "\u{201c}", "\u{201d}"]),
    ("es", ["\u{ab}", "\u{bb}", "\u{201c}", "\u{201d}"]),
    ("pt", ["\u{ab}", "\u{bb}", "\u{201c}", "\u{201d}"]),
    ("nl", ["\u{201c}", "\u{201d}", "\u{2018}", "\u{2019}"]),
    ("nb", ["\u{ab}", "\u{bb}", "\u{2018}", "\u{2019}"]),
    ("nn", ["\u{ab}", "\u{bb}", "\u{2018}", "\u{2019}"]),
    ("uk", ["\u{ab}", "\u{bb}", "\u{201e}", "\u{201c}"]),
];

/// The options of [`smart_quotes`]; a glyph given here replaces the locale's.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct SmartQuotesOptions {
    /// Exact locale, then its language; an unknown locale uses English.
    pub locale: Option<String>,
    /// The opening double quotation glyph.
    pub open_double_quote: Option<String>,
    /// The closing double quotation glyph.
    pub close_double_quote: Option<String>,
    /// The opening single quotation glyph.
    pub open_single_quote: Option<String>,
    /// The closing single quotation glyph.
    pub close_single_quote: Option<String>,
}

/// The quote glyphs a host writes for smart punctuation (C2-X-075): open and
/// close double, open and close single quote, and the apostrophe (C2-I-105).
///
/// ```
/// use carve::api::extensions::QuoteGlyphs;
///
/// let german = QuoteGlyphs::for_locale("de-AT");
/// assert_eq!(german.open_double, "\u{201e}");
/// assert_eq!(german.apostrophe, "\u{2019}");
/// let straight = QuoteGlyphs::new("\"", "\"", "'", "'").with_apostrophe("'");
/// assert_eq!(straight.close_single, "'");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct QuoteGlyphs {
    /// The opening double quotation glyph.
    pub open_double: String,
    /// The closing double quotation glyph.
    pub close_double: String,
    /// The opening single quotation glyph.
    pub open_single: String,
    /// The closing single quotation glyph.
    pub close_single: String,
    /// The apostrophe glyph, `’` unless set.
    pub apostrophe: String,
}

impl QuoteGlyphs {
    /// The four quote glyphs, with the apostrophe `’`.
    #[must_use]
    pub fn new(
        open_double: impl Into<String>,
        close_double: impl Into<String>,
        open_single: impl Into<String>,
        close_single: impl Into<String>,
    ) -> Self {
        Self {
            open_double: open_double.into(),
            close_double: close_double.into(),
            open_single: open_single.into(),
            close_single: close_single.into(),
            apostrophe: APOSTROPHE.to_string(),
        }
    }

    /// These glyphs with another apostrophe.
    #[must_use]
    pub fn with_apostrophe(mut self, apostrophe: impl Into<String>) -> Self {
        self.apostrophe = apostrophe.into();
        self
    }

    /// The glyphs of the locale, then of its language subtag, English when
    /// the table has neither (C2-X-075).
    #[must_use]
    pub fn for_locale(locale: &str) -> Self {
        let [a, b, c, d] = *quote_glyphs_for_locale(locale);
        Self::new(a, b, c, d)
    }

    /// The glyph row the resolver indexes: four quotes, then the apostrophe.
    pub(crate) fn row(&self) -> crate::resolve::plain::QuoteGlyphs {
        [
            self.open_double.clone(),
            self.close_double.clone(),
            self.open_single.clone(),
            self.close_single.clone(),
            self.apostrophe.clone(),
        ]
    }
}

const APOSTROPHE: &str = "\u{2019}";

fn row(key: &str) -> Option<&'static QuoteCharacters> {
    SMART_QUOTE_LOCALES
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(key))
        .map(|(_, quotes)| quotes)
}

/// The exact locale, then its language subtag.
fn lookup(locale: &str) -> Option<&'static QuoteCharacters> {
    let normalized = locale.replace('_', "-").to_ascii_lowercase();
    let language = normalized.split('-').next().unwrap_or(&normalized);
    row(&normalized).or_else(|| row(language))
}

/// The glyphs of the locale or its language, English when the table has neither (C2-X-075).
pub(crate) fn quote_glyphs_for_locale(locale: &str) -> &'static QuoteCharacters {
    lookup(locale).unwrap_or(&ENGLISH)
}

/// The locales of the table.
#[must_use]
pub fn smart_quote_locales() -> Vec<&'static str> {
    SMART_QUOTE_LOCALES.iter().map(|(name, _)| *name).collect()
}

/// Whether the locale or its language is in the table.
#[must_use]
pub fn is_smart_quote_locale_supported(locale: &str) -> bool {
    lookup(locale).is_some()
}

/// The `carve.smartQuotes` bundle.
#[must_use]
pub fn smart_quotes(options: SmartQuotesOptions) -> Bundle {
    let quotes = lookup(options.locale.as_deref().unwrap_or("en")).unwrap_or(&ENGLISH);
    let apostrophe = options
        .close_single_quote
        .clone()
        .unwrap_or_else(|| APOSTROPHE.to_string());
    let pick = |given: Option<String>, at: usize| {
        given.unwrap_or_else(|| quotes.get(at).copied().unwrap_or_default().to_string())
    };
    let glyphs = QuoteGlyphs::new(
        pick(options.open_double_quote, 0),
        pick(options.close_double_quote, 1),
        pick(options.open_single_quote, 2),
        pick(options.close_single_quote, 3),
    )
    .with_apostrophe(apostrophe);
    Bundle {
        extensions: vec![Extension {
            trusted_raw: true,
            declaration: declaration("carve.smartQuotes", &[]),
            renderers: Vec::new(),
            transform: None,
        }],
        matchers: Vec::new(),
        host: HostFields {
            semantic_keys: None,
            quotes: Some(glyphs),
        },
    }
}
