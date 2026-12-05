//! The writer registry: one interface for every output format that writes a
//! resolved 0.2 tree (C2-W-001). HTML and Carve are built in, and so are the
//! exports of [`crate::export`] under the reserved targets `markdown`,
//! `plain` and `ansi`.

use super::{Entry, Error, Options, Tree};
use crate::options::HeadingIds;
use std::collections::BTreeMap;
use std::sync::Arc;

/// The options every writer takes. `align_tables` and `normalize` are the
/// format options of `data/options.json`; `render` holds the render options a
/// writer such as HTML reads.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct WriteOptions {
    /// Align table columns in the written source.
    pub align_tables: bool,
    /// Ignore authored layout while writing.
    pub normalize: bool,
    /// Options passed to the HTML renderer.
    pub render: Options,
    /// ANSI export only: false keeps terminal layout without SGR sequences.
    pub ansi_colors: Option<bool>,
    /// The standard extensions the Carve writer enables, by name (`carve.tabs`).
    pub extensions: Vec<String>,
    /// The sidecar returned with the tree (C2-L-004), as its JSON value. The
    /// Carve writer reads its spellings (C2-W-083); `normalize` ignores it.
    pub layout: Option<serde_json::Value>,
}

/// Settings accepted by source formatting (C2-H-137). Render-only settings
/// cannot be supplied to this stage.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct FormatOptions {
    /// Align table columns in canonical source.
    pub align_tables: bool,
    /// Ignore authored layout while formatting.
    pub normalize: bool,
    /// Standard extensions enabled while parsing and formatting.
    pub extensions: Vec<String>,
    /// Heading identifier policy used during resolution.
    pub heading_ids: HeadingIds,
    /// Include resolver used while parsing the source.
    pub includes: Option<crate::include::Includes>,
}

impl FormatOptions {
    pub(crate) fn parse_options(&self) -> Options {
        Options {
            heading_ids: self.heading_ids,
            includes: self.includes.clone(),
            ..Options::default()
        }
    }
}

impl TryFrom<&FormatOptions> for FormatOptions {
    type Error = Error;

    fn try_from(options: &FormatOptions) -> Result<Self, Self::Error> {
        Ok(options.clone())
    }
}

impl TryFrom<&WriteOptions> for FormatOptions {
    type Error = Error;

    fn try_from(options: &WriteOptions) -> Result<Self, Self::Error> {
        if options.render.profile != crate::options::Profile::default() {
            return Err(Error::option("profile", "not an option of format"));
        }
        if !options.render.id_prefix.is_empty() {
            return Err(Error::option("idPrefix", "not an option of format"));
        }
        Ok(Self {
            align_tables: options.align_tables,
            normalize: options.normalize,
            extensions: options.extensions.clone(),
            heading_ids: options.render.heading_ids,
            includes: options.render.includes.clone(),
        })
    }
}

/// The output of a writer and its record (C2-W-134).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Written {
    /// The written output.
    pub output: String,
    /// Diagnostics emitted by this operation.
    pub diagnostics: Vec<Entry>,
}

/// A writer of one target format. It refuses with [`Error::Write`] where
/// C2-W-134 makes a loss an error.
pub trait Writer: Send + Sync {
    /// The target name, such as `html`, `carve` or `markdown`.
    fn target(&self) -> &str;

    /// Writes the tree.
    ///
    /// # Errors
    ///
    /// [`Error::Write`] for a refused tree; any error of the calls it uses.
    fn write(&self, tree: &Tree, opts: &WriteOptions) -> Result<Written, Error>;
}

/// The built-in HTML writer: the render of a supplied tree (C2-A-135).
#[derive(Debug, Clone, Copy, Default)]
pub struct HtmlWriter;

impl Writer for HtmlWriter {
    #[allow(clippy::unnecessary_literal_bound)] // the trait lets other writers borrow
    fn target(&self) -> &str {
        "html"
    }

    fn write(&self, tree: &Tree, opts: &WriteOptions) -> Result<Written, Error> {
        let rendered = super::render_tree_with_diagnostics(tree, &opts.render)?;
        Ok(Written {
            output: rendered.html,
            diagnostics: rendered.diagnostics,
        })
    }
}

/// The built-in Carve writer (`writer.md`): canonical source for a tree, and
/// the losses of C2-W-011 in its record. [`super::Carve::write`] refuses with
/// [`Error::Write`] where that record holds one (C2-W-134).
#[derive(Debug, Clone, Copy, Default)]
pub struct CarveWriter;

impl Writer for CarveWriter {
    #[allow(clippy::unnecessary_literal_bound)] // the trait lets other writers borrow
    fn target(&self) -> &str {
        "carve"
    }

    fn write(&self, tree: &Tree, opts: &WriteOptions) -> Result<Written, Error> {
        check_extensions(&opts.extensions)?;
        let mut settings = crate::write::Settings {
            align_tables: opts.align_tables,
            extensions: opts.extensions.clone(),
            layout: None,
            source: None,
            scope: None,
            fallback_source: None,
            text_at: false,
            parsed_source: false,
        }
        .with_layout(opts.layout.as_ref());
        // C2-W-127: `normalize` writes as if there were no sidecar, but the authored-block fallback of C2-W-088 still
        // reads its source.
        if opts.normalize {
            settings.layout = None;
            settings.fallback_source = settings.source.take();
        }
        // A tree from this engine's parse is already normalized. Its typed
        // view needs no JSON wire copy or scan of normalization facts.
        if tree.resolved_heading_ids().is_some()
            && settings.layout.is_none()
            && opts.extensions.is_empty()
        {
            let arena = crate::Arena::new();
            let document = tree.document().in_arena(&arena);
            let pool = crate::write::Pool::new();
            let (output, diagnostics) =
                crate::write::write_view(crate::view::V::Doc(&document), &pool, &settings);
            return Ok(Written {
                output,
                diagnostics,
            });
        }
        let arena = crate::Arena::new();
        let document = tree.document().in_arena(&arena);
        let view = crate::view::V::Doc(&document);
        let facts = crate::write::JsonFacts::of_view(view);
        if !facts.needs_normalizing() {
            let pool = crate::write::Pool::new();
            let (output, diagnostics) =
                crate::write::write_owned_view(view, &pool, &settings, facts);
            return Ok(Written {
                output,
                diagnostics,
            });
        }
        let (output, diagnostics) = crate::write::write_owned_normalized(tree, &settings, &facts);
        Ok(Written {
            output,
            diagnostics,
        })
    }
}

/// The JSON value of a tree's wire form; trees nest past the default recursion limit.
pub(crate) fn tree_value(json: &str) -> Result<serde_json::Value, Error> {
    let mut de = serde_json::Deserializer::from_str(json);
    de.disable_recursion_limit();
    serde::Deserialize::deserialize(&mut de).map_err(|e: serde_json::Error| Error::Write {
        target: "carve".into(),
        message: e.to_string(),
        diagnostics: Vec::new(),
    })
}

/// The standard extensions this engine knows (`data/extensions.json`).
pub(crate) fn check_extensions(names: &[String]) -> Result<(), Error> {
    match names.iter().find(|n| {
        !matches!(
            n.as_str(),
            "carve.tabs"
                | "carve.tab"
                | "carve.wiki"
                | "carve.cite"
                | "carve.imgFence.img"
                | "carve.imgFence.image"
        ) && super::extensions::standard(n).is_none()
    }) {
        Some(n) => Err(Error::option(
            "extensions",
            format!("unknown standard extension {n}"),
        )),
        None => Ok(()),
    }
}

/// Writers by target name. [`Writers::default`] holds the built-in writers.
#[derive(Clone)]
#[non_exhaustive]
pub struct Writers {
    by_target: BTreeMap<String, Arc<dyn Writer>>,
}

impl Default for Writers {
    fn default() -> Self {
        let mut by_target: BTreeMap<String, Arc<dyn Writer>> = BTreeMap::new();
        by_target.insert("html".into(), Arc::new(HtmlWriter));
        by_target.insert("carve".into(), Arc::new(CarveWriter));
        for target in crate::export::EXPORT_TARGETS {
            by_target.insert(
                target.name().into(),
                Arc::new(crate::export::ExportWriter(target)),
            );
        }
        Self { by_target }
    }
}

impl std::fmt::Debug for Writers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.by_target.keys()).finish()
    }
}

impl Writers {
    /// Adds a writer.
    ///
    /// # Errors
    ///
    /// [`Error::Option`] when a writer already has the target name, or the
    /// name is one the exports reserve (`markdown`, `plain`, `ansi`).
    pub fn register(&mut self, writer: Arc<dyn Writer>) -> Result<(), Error> {
        let target = writer.target().to_string();
        if crate::export::Target::from_name(&target).is_some() {
            return Err(Error::option(
                "writers",
                format!("the target {target} is reserved"),
            ));
        }
        if self.by_target.contains_key(&target) {
            return Err(Error::option(
                "writers",
                format!("a writer for {target} is already registered"),
            ));
        }
        self.by_target.insert(target, writer);
        Ok(())
    }

    /// The registered target names, sorted.
    #[must_use]
    pub fn targets(&self) -> Vec<&str> {
        self.by_target.keys().map(String::as_str).collect()
    }

    /// The writer of a target.
    #[must_use]
    pub fn get(&self, target: &str) -> Option<&Arc<dyn Writer>> {
        self.by_target.get(target)
    }
}
