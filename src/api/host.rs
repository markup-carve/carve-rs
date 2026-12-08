//! Building a [`Carve`] host: writers, extensions, standard extensions and
//! bundles.

use super::error::Error;
use super::extension::Extension;
use super::writer::{Writer, Writers};
use super::{Carve, extensions};

impl Carve {
    /// A host with the built-in writers.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The writer registry.
    #[must_use]
    pub fn writers(&self) -> &Writers {
        &self.writers
    }

    /// Whether this host has registered the named qualified extension.
    #[must_use]
    pub fn has_extension(&self, name: &str) -> bool {
        self.extensions.declaration(name).is_some()
    }

    /// Adds a writer; see [`Writers::register`].
    ///
    /// # Errors
    ///
    /// [`Error::Option`] when the target is already registered.
    pub fn register_writer(&mut self, writer: std::sync::Arc<dyn Writer>) -> Result<(), Error> {
        self.writers.register(writer)
    }

    /// PROVISIONAL (C2-X-033, C2-X-052, C2-X-053): registers an extension. Its
    /// renderers and transform take part in the render calls of this host.
    ///
    /// # Errors
    ///
    /// [`Error::Option`] for an unqualified name, an empty version, a name and
    /// version already registered, or two renderers for one channel.
    pub fn register_extension(&mut self, extension: Extension) -> Result<(), Error> {
        self.extensions.register(extension)
    }

    /// PROVISIONAL: enables a standard extension of `data/extensions.json`.
    /// This engine has `carve.tabs` (C2-X-039): its matcher claims `tabs`
    /// divs in [`Carve::parse`] and the render calls, and with `renderer` its
    /// standard renderers render it in both channels (C2-X-043, C2-X-052).
    ///
    /// # Errors
    ///
    /// [`Error::Option`] for a name this engine has no standard extension for.
    pub fn enable_standard(&mut self, name: &str, renderer: bool) -> Result<(), Error> {
        // C2-X-057: with its renderer, `carve.wiki` is the wikilinks bundle.
        if name == "carve.wiki" && renderer {
            return self.register(extensions::wikilinks(
                extensions::WikilinksOptions::default(),
            ));
        }
        // C2-X-058: with its renderer, `carve.cite` is the citations bundle.
        if name == "carve.cite" && renderer {
            return self.register(extensions::citations(
                extensions::CitationsOptions::default(),
            ));
        }
        if let Some(mut bundle) = extensions::standard(name) {
            if !renderer {
                bundle = bundle.without_renderers();
            }
            // C2-X-072: `carve.glossary` brings `carve.term` and `carve.index`
            // brings `carve.indexTerm`; a member that another standard name
            // already brought registers once, keeping a renderer either asked for.
            let mut upgrade = Vec::new();
            let mut taken = Vec::new();
            for e in std::mem::take(&mut bundle.extensions) {
                let by = |own: bool| {
                    self.brought
                        .iter()
                        .any(|(member, via)| *member == e.declaration.name && (via == name) == own)
                };
                let shared = by(false) && !by(true);
                if !shared {
                    bundle.extensions.push(e);
                    continue;
                }
                taken.push(e.declaration.name.clone());
                if !e.renderers.is_empty() && !self.extensions.renders(&e.declaration) {
                    upgrade.push(e);
                }
            }
            bundle.matchers.retain(|m| !taken.contains(&m.extension));
            let members: Vec<String> = bundle
                .extensions
                .iter()
                .map(|e| e.declaration.name.clone())
                .chain(taken)
                .collect();
            self.register(bundle)?;
            for e in upgrade {
                self.extensions.replace(e);
            }
            self.brought
                .extend(members.into_iter().map(|m| (m, name.to_string())));
            return Ok(());
        }
        self.standard.enable(name, renderer)
    }

    /// Registers the standard tabs renderer with its host mode, `css` or `aria`
    /// (C2-X-043, C2-X-048, C2-X-056).
    ///
    /// # Errors
    ///
    /// [`Error::Option`] for a mode other than `css` or `aria`.
    pub fn enable_standard_tabs_renderer(&mut self, mode: &str) -> Result<(), Error> {
        let aria = match mode {
            "css" => false,
            "aria" => true,
            _ => {
                return Err(Error::option(
                    "mode",
                    "tabs renderer mode must be css or aria",
                ));
            }
        };
        self.enable_standard("carve.tabs", true)?;
        self.standard.tabs_aria = aria;
        Ok(())
    }

    /// Registers the standard `carve.cite` renderer, the citations bundle, with
    /// its host mode, `numbered` or `author-date` (C2-X-058, C2-X-068).
    ///
    /// # Errors
    ///
    /// [`Error::Option`] for a mode other than `numbered` or `author-date`.
    pub fn enable_standard_cite_renderer(&mut self, mode: &str) -> Result<(), Error> {
        let mode = match mode {
            "numbered" => extensions::CitationMode::Numbered,
            "author-date" => extensions::CitationMode::AuthorDate,
            _ => {
                return Err(Error::option(
                    "mode",
                    "citations mode must be numbered or author-date",
                ));
            }
        };
        self.register(extensions::citations(extensions::CitationsOptions {
            mode,
            ..extensions::CitationsOptions::default()
        }))
    }

    /// PROVISIONAL: registers a bundle of [`extensions`]: its extensions as
    /// [`Carve::register_extension`] does, and its matchers, which claim in
    /// [`Carve::parse`] and the render calls (C2-X-005).
    ///
    /// # Errors
    ///
    /// [`Error::Option`] as [`Carve::register_extension`], for a matcher of an
    /// extension the bundle does not declare, and for a second claim of one
    /// source name (C2-X-014). Nothing is registered then.
    pub fn register(&mut self, bundle: extensions::Bundle) -> Result<(), Error> {
        let mut next = self.clone();
        let mut matchers = next.matchers.clone();
        for m in &bundle.matchers {
            if !bundle
                .extensions
                .iter()
                .any(|e| e.declaration.name == m.extension)
            {
                return Err(Error::option(
                    "extensions",
                    format!(
                        "the matcher of {} names no extension of its bundle",
                        m.extension
                    ),
                ));
            }
            matchers.check(m)?;
            matchers.push(extensions::Matcher {
                extension: String::new(),
                form: m.form,
                name: m.name.clone(),
                claimer: Box::new(|_: &extensions::Claim<'_>| None),
            });
        }
        for e in bundle.extensions {
            next.extensions.register(e)?;
        }
        for m in bundle.matchers {
            next.matchers.push(m);
        }
        next.host.merge(bundle.host);
        next.quote_glyphs = next.host.quote_glyphs();
        *self = next;
        Ok(())
    }

    pub(super) fn plain(&self) -> bool {
        self.extensions.is_empty()
            && self.standard.is_empty()
            && self.matchers.is_empty()
            && self.host.is_empty()
    }
}
