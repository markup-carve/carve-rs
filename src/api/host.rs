//! Building a [`Carve`] host: writers, extensions, standard extensions and
//! bundles.

use super::error::Error;
use super::extension::Extension;
use super::writer::{Writer, Writers};
use super::{Carve, extensions};

/// How [`Carve::enable_standard`] enables a standard extension.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct StandardOptions {
    /// Registers the standard renderers too.
    pub renderer: bool,
    /// The host mode of the `carve.tabs` renderer (C2-X-043, C2-X-056).
    pub tabs_mode: extensions::TabsMode,
    /// The host mode of the `carve.cite` renderer (C2-X-058, C2-X-068).
    pub citation_mode: extensions::CitationMode,
}

/// `true` registers the standard renderers with default modes, `false` the
/// matcher only.
impl From<bool> for StandardOptions {
    fn from(renderer: bool) -> Self {
        Self::new().with_renderer(renderer)
    }
}

impl StandardOptions {
    /// The matcher only: no renderer, default modes.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets whether the standard renderers are registered.
    #[must_use]
    pub const fn with_renderer(mut self, renderer: bool) -> Self {
        self.renderer = renderer;
        self
    }

    /// Sets the tabs renderer mode.
    #[must_use]
    pub const fn with_tabs_mode(mut self, mode: extensions::TabsMode) -> Self {
        self.tabs_mode = mode;
        self
    }

    /// Sets the citations renderer mode.
    #[must_use]
    pub const fn with_citation_mode(mut self, mode: extensions::CitationMode) -> Self {
        self.citation_mode = mode;
        self
    }
}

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

    /// The declarations of every extension this host knows, those of its own settings among them.
    pub(crate) fn declarations(&self) -> Vec<super::ExtensionDeclaration> {
        let mut known = self.extensions.declarations();
        known.extend(self.standard.declarations());
        known
    }

    /// Adds a writer; see [`Writers::register`].
    ///
    /// # Errors
    ///
    /// [`Error::Option`] when the target is already registered.
    pub fn register_writer(&mut self, writer: std::sync::Arc<dyn Writer>) -> Result<(), Error> {
        self.writers.register(writer)
    }

    /// Registers an extension (C2-X-033, C2-X-052, C2-X-053). Its renderers
    /// and transform take part in the render calls of this host.
    ///
    /// # Errors
    ///
    /// [`Error::Option`] for an unqualified name, an empty version, a name and
    /// version already registered, or two renderers for one channel.
    pub fn register_extension(&mut self, extension: Extension) -> Result<(), Error> {
        self.extensions.register(extension)
    }

    /// Enables a standard extension of `data/extensions.json` by its
    /// catalog variant: its matcher claims in [`Carve::parse`] and the render
    /// calls, and with [`StandardOptions::with_renderer`] (or `true`) its standard
    /// renderers render it in both channels (C2-X-043, C2-X-052).
    ///
    /// # Errors
    ///
    /// [`Error::Option`] if a catalog entry has no matching engine bundle.
    pub fn enable_standard(
        &mut self,
        name: super::StandardExtension,
        options: impl Into<StandardOptions>,
    ) -> Result<(), Error> {
        let name = name.as_str();
        let StandardOptions {
            renderer,
            tabs_mode,
            citation_mode,
        } = options.into();
        // C2-X-057: with its renderer, `carve.wiki` is the wikilinks bundle.
        if name == "carve.wiki" && renderer {
            return self.register(extensions::wikilinks(
                extensions::WikilinksOptions::default(),
            ));
        }
        // C2-X-058: with its renderer, `carve.cite` is the citations bundle.
        if name == "carve.cite" && renderer {
            return self.register(extensions::citations(extensions::CitationsOptions {
                mode: citation_mode,
                ..extensions::CitationsOptions::default()
            }));
        }
        if name == "carve.tabs" {
            // C2-X-048, C2-X-056: the host mode of the tabs renderer.
            self.standard.tabs_aria = tabs_mode == extensions::TabsMode::Aria;
        }
        self.enable_standard_bundle(name, renderer)
    }

    /// Gives the member `name` of an enabled standard bundle its standard
    /// renderers, its matcher staying as the bundle registered it (C2-X-072).
    /// False when no enabled bundle brought `name`.
    pub(super) fn enable_member_renderer(&mut self, name: &str) -> bool {
        let Some((_, via)) = self.brought.iter().find(|(member, _)| member == name) else {
            return false;
        };
        let member = [via.as_str(), name]
            .into_iter()
            .filter_map(extensions::standard)
            .flat_map(|bundle| bundle.extensions)
            .find(|e| e.declaration.name == name && !e.renderers.is_empty());
        let Some(member) = member else {
            return false;
        };
        if !self.extensions.renders(&member.declaration) {
            self.extensions.replace(member);
        }
        true
    }

    fn enable_standard_bundle(&mut self, name: &str, renderer: bool) -> Result<(), Error> {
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
        self.standard.enable(name, renderer)?;
        self.matchers.tabs = self.standard.tabs;
        Ok(())
    }

    /// Registers a bundle of [`extensions`]: its extensions as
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
                claimer: extensions::ClaimerSlot::Host(Box::new(|_: &extensions::Claim<'_>| None)),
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

impl extensions::Matchers {
    pub(super) fn div_names(&self) -> impl Iterator<Item = &str> {
        self.names(extensions::Form::Div)
            .chain(self.tabs.then_some("tabs"))
    }
}
