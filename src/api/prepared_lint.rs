//! Prepared lint documents and their retained records (C2-T-005).

use super::{
    Entry, Error, Input, LintOptions, Linted, Options, Parsed, Tree, calls::check_length, options,
    parse_with_diagnostics, record,
};
use crate::include::{Cause, Request, Resolver};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// An owned document, parse record, and lint facts prepared with one set of
/// lint options (C2-T-005). Pass a reference to [`super::lint`] to read its record.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct PreparedLint {
    document: Tree,
    diagnostics: Vec<Entry>,
    suppressed_diagnostics: usize,
    options: LintOptions,
    lint_record: Vec<Entry>,
    lint_suppressed: usize,
}

impl PreparedLint {
    /// The resolved document prepared for lint.
    #[must_use]
    pub fn document(&self) -> &Tree {
        &self.document
    }

    /// The parse record retained with the document.
    #[must_use]
    pub fn diagnostics(&self) -> &[Entry] {
        &self.diagnostics
    }

    /// The include diagnostics left out of [`PreparedLint::diagnostics`] by the record cap.
    #[must_use]
    pub fn suppressed_diagnostics(&self) -> usize {
        self.suppressed_diagnostics
    }

    /// The lint options captured at preparation.
    #[must_use]
    pub fn options(&self) -> &LintOptions {
        &self.options
    }
}

/// A source input or prepared handle accepted by [`super::lint`]. Generic callers
/// with `impl Into<Input<'a>>` keep their source-input contract.
pub trait LintArgument<'a> {
    /// The lint record of this argument.
    ///
    /// # Errors
    ///
    /// As [`super::lint`].
    fn lint(self, opts: &LintOptions) -> Result<Linted, Error>;
}

impl<'a, T: Into<Input<'a>>> LintArgument<'a> for T {
    fn lint(self, opts: &LintOptions) -> Result<Linted, Error> {
        options::check_lint(opts)?;
        let (diagnostics, suppressed_diagnostics) = lint_source_keeping(self.into(), opts, None);
        Ok(Linted {
            diagnostics,
            suppressed_diagnostics,
        })
    }
}

impl<'a> LintArgument<'a> for &'a PreparedLint {
    fn lint(self, _opts: &LintOptions) -> Result<Linted, Error> {
        Ok(Linted {
            diagnostics: self.lint_record.clone(),
            suppressed_diagnostics: self.lint_suppressed,
        })
    }
}

type IncludeKey = (String, Option<String>, String, Option<String>);
type IncludeResult = Result<(Vec<u8>, String), Cause>;

struct StableResolver {
    resolver: Resolver,
    cache: Mutex<HashMap<IncludeKey, IncludeResult>>,
}

impl StableResolver {
    fn resolve(&self, request: &Request<'_>) -> IncludeResult {
        let key = (
            request.path.to_string(),
            request.section.map(str::to_string),
            request.options.to_string(),
            request.from.map(str::to_string),
        );
        if let Some(value) = self
            .cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
            .cloned()
        {
            return value;
        }
        let value = (self.resolver)(request);
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key, value.clone());
        value
    }
}

fn stable_lint_options(opts: &LintOptions) -> LintOptions {
    let mut stable = opts.clone();
    if let Some(includes) = stable.includes.as_mut() {
        let resolver = Arc::new(StableResolver {
            resolver: Arc::clone(&includes.resolver),
            cache: Mutex::new(HashMap::new()),
        });
        includes.resolver = Arc::new(move |request| resolver.resolve(request));
    }
    stable
}

/// Prepare a resolved document, parse record, and lint facts for later linting.
/// Options are captured here; the options argument to [`super::lint`] is ignored
/// for a prepared handle. The document and parse record come from the pass the
/// lint itself parsed, so the source is parsed once.
///
/// # Errors
///
/// As [`parse_with_diagnostics`] or [`super::lint`].
pub fn prepare_lint<'a>(
    input: impl Into<Input<'a>>,
    opts: &LintOptions,
) -> Result<PreparedLint, Error> {
    options::check_lint(opts)?;
    let input = input.into();
    let stable = stable_lint_options(opts);
    let parse_opts = Options {
        heading_ids: stable.heading_ids,
        includes: stable.includes.clone(),
        ..Options::default()
    };
    check_length(input.len(), &parse_opts)?;
    // A byte source that is not UTF-8 parses at its original offsets, which the
    // lint of its decoded text does not share.
    let decoded = matches!(input, Input::Bytes(bytes) if std::str::from_utf8(bytes).is_err());
    let mut kept = None;
    let (lint_record, lint_suppressed) =
        lint_source_keeping(input, &stable, (!decoded).then_some(&mut kept));
    let parsed = match kept {
        Some(kept) => kept_parse(input, &parse_opts, kept),
        None => parse_with_diagnostics(input, &parse_opts)?,
    };
    Ok(PreparedLint {
        document: parsed.tree,
        diagnostics: parsed.diagnostics,
        suppressed_diagnostics: parsed.suppressed_diagnostics,
        options: opts.clone(),
        lint_record,
        lint_suppressed,
    })
}

/// The [`parse_with_diagnostics`] result of the pass a lint kept.
fn kept_parse(input: Input<'_>, opts: &Options, kept: crate::Kept) -> Parsed {
    let top = opts.includes.as_ref().and_then(|i| i.file.clone());
    let tree = Tree::parsed(
        kept.document,
        kept.json,
        top,
        kept.sources,
        opts.heading_ids,
    )
    .with_positions(opts.positions);
    let (mut diagnostics, suppressed_diagnostics) = record::cap_includes(&kept.diagnostics);
    input.remap(&mut diagnostics);
    Parsed {
        tree,
        diagnostics,
        suppressed_diagnostics,
    }
}

fn lint_source_keeping(
    input: Input<'_>,
    opts: &LintOptions,
    kept: Option<&mut Option<crate::Kept>>,
) -> (Vec<Entry>, usize) {
    let found = crate::lint::lint_keeping(&input.text(), opts, kept);
    let (mut entries, suppressed) = record::cap_includes(&found);
    input.remap(&mut entries);
    (entries, suppressed)
}

#[cfg(test)]
mod tests {
    use super::{LintOptions, prepare_lint};
    use crate::include::{Cause, Includes};
    use crate::options::HeadingIds;
    use std::sync::Arc;

    fn prepares(run: impl FnOnce()) -> usize {
        crate::PREPARE_COUNT.with(|count| count.set(0));
        run();
        crate::PREPARE_COUNT.with(std::cell::Cell::get)
    }

    /// A prepared call parses no more often than the lint of the same source alone.
    #[test]
    fn prepared_lint_costs_no_parse_beyond_its_lint() {
        let includes = Includes::new(Arc::new(|request| {
            (request.path == "a.crv")
                .then(|| (b"# Inner\n".to_vec(), "a.crv".to_string()))
                .ok_or(Cause::NotFound)
        }));
        for (resolver, heading_ids) in [
            (false, HeadingIds::KeepCase),
            (false, HeadingIds::Lower),
            (true, HeadingIds::KeepCase),
            (true, HeadingIds::Lower),
        ] {
            let opts = LintOptions {
                includes: resolver.then(|| includes.clone()),
                heading_ids,
                ..LintOptions::default()
            };
            for source in ["# Heading\n\n[broken][]\n", "{{ a.crv }}\n\n# Heading\n"] {
                let alone = prepares(|| {
                    let _ = crate::lint::lint(source, &opts);
                });
                let prepared = prepares(|| {
                    assert!(prepare_lint(source, &opts).is_ok());
                });
                assert!(
                    prepared <= alone,
                    "{source:?} {resolver} {heading_ids:?}: prepared {prepared}, lint {alone}"
                );
            }
        }
    }
}
