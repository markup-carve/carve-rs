//! Prepared lint documents and their retained records (C2-T-005).

use super::{
    Entry, Error, Input, LintOptions, LintResult, ParseResult, RenderOptions, Tree,
    calls::check_length, options, parse_with_diagnostics, record,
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

    /// `lint` of a prepared handle: the lint record of the source with the
    /// options captured at preparation (C2-W-103).
    #[must_use]
    pub fn lint(&self) -> LintResult {
        LintResult {
            diagnostics: self.lint_record.clone(),
            suppressed_diagnostics: self.lint_suppressed,
        }
    }
}

type IncludeKey = (String, Option<String>, String, Option<String>);
type IncludeResult = Result<crate::include::IncludeAnswer, Cause>;

struct StableResolver {
    resolver: Resolver,
    cache: Mutex<HashMap<IncludeKey, IncludeResult>>,
}

impl StableResolver {
    fn resolve(&self, request: &Request<'_>) -> IncludeResult {
        let key = (
            request.path.to_string(),
            request.section.map(str::to_string),
            serde_json::to_string(&request.options).unwrap_or_default(),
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
/// Options are captured here; [`PreparedLint::lint`] reads them. The document and parse record come from the pass the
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
    let parse_opts = parse_options(&stable);
    check_length(input.len(), &parse_opts)?;
    // A byte source that is not UTF-8 parses at its original offsets, which the
    // lint of its decoded text does not share.
    let decoded = matches!(input, Input::Bytes(bytes) if std::str::from_utf8(bytes).is_err());
    let mut kept = None;
    let (lint_record, lint_suppressed) =
        lint_source_keeping(input, &stable, (!decoded).then_some(&mut kept));
    let parsed = match kept {
        Some(kept) => kept_parse(input, &parse_opts, kept),
        None if stable.extensions.is_empty() => {
            parse_with_diagnostics(input, &parse_opts.parse_options())?
        }
        None => super::Carve::lint_host(&stable.extensions)?.parse_claiming(input, &parse_opts)?,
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

fn parse_options(stable: &LintOptions) -> RenderOptions {
    RenderOptions {
        heading_ids: stable.heading_ids,
        includes: stable.includes.clone(),
        ..RenderOptions::default()
    }
}

/// The document of [`prepare_lint`] without its lint.
#[cfg(feature = "fs")]
pub(crate) fn parse_for_lint(source: &str, opts: &LintOptions) -> Result<Tree, Error> {
    let stable = stable_lint_options(opts);
    let parse_opts = parse_options(&stable);
    let parsed = if stable.extensions.is_empty() {
        parse_with_diagnostics(source, &parse_opts.parse_options())?
    } else {
        super::Carve::lint_host(&stable.extensions)?.parse_claiming(source, &parse_opts)?
    };
    Ok(parsed.tree)
}

/// The [`parse_with_diagnostics`] result of the pass a lint kept.
fn kept_parse(input: Input<'_>, opts: &RenderOptions, kept: crate::Kept) -> ParseResult {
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
    diagnostics.extend(kept.claims);
    input.remap(&mut diagnostics);
    ParseResult {
        tree,
        diagnostics,
        suppressed_diagnostics,
    }
}

pub(super) fn lint_source_keeping(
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
            ((request.path == "a.crv")
                .then(|| (b"# Inner\n".to_vec(), "a.crv".to_string()))
                .ok_or(Cause::NotFound))
            .map(|(text, id)| crate::include::IncludeAnswer::new(text, id))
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
