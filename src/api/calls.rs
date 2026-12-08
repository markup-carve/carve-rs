//! The free functions of the library: parse, render, lint, include
//! dependencies and the tree encoders.

use super::Value;
use super::error::Error;
use super::prepared_lint::LintArgument;
use super::record::Entry;
use super::writer::Written;
use super::{
    Carve, EncodeOptions, Input, Parsed, ParsedLayout, Rendered, SourceLayout, Tree, layout,
    options, record,
};
use crate::Arena;
use crate::include::Dependency;
use crate::lint::LintOptions;
use crate::options::Options;

/// C2-W-134: a call that returns only source refuses a result with a writer loss.
pub(super) fn refuse_losses(written: Written) -> Result<String, Error> {
    if !crate::write::has_loss(&written.diagnostics) {
        return Ok(written.output);
    }
    let found: Vec<String> = written
        .diagnostics
        .iter()
        .filter(|e| crate::write::has_loss(std::slice::from_ref(e)))
        .map(|e| format!("{} at {}", e.code, e.path.as_deref().unwrap_or("")))
        .collect();
    Err(Error::Write {
        target: "carve".into(),
        message: format!(
            "the source cannot be returned without its loss report: {}",
            found.join(", ")
        ),
        diagnostics: written.diagnostics,
    })
}

pub(super) fn unsupported_as(e: Error, call: &'static str) -> Error {
    match e {
        Error::Unsupported { .. } => Error::Unsupported { call },
        other => other,
    }
}

/// C2-H-163: a source longer than the `max_length` of its profile is
/// refused before it is parsed; any source past `u32::MAX` bytes too.
pub(super) fn check_length(len: usize, opts: &Options) -> Result<(), Error> {
    let profile = opts.profile.name();
    let limit = crate::tables::PROFILES
        .iter()
        .find(|p| p.name == profile)
        .and_then(|p| p.max_length)
        .unwrap_or(u32::MAX as usize)
        .min(u32::MAX as usize);
    if len > limit {
        return Err(Error::Input {
            profile: profile.to_string(),
            limit,
        });
    }
    Ok(())
}

/// A tree's JSON text as a value; trees nest past `serde_json`'s default
/// recursion limit of 128.
pub(crate) fn deep_json(text: &str) -> serde_json::Result<Value> {
    let mut de = serde_json::Deserializer::from_str(text);
    de.disable_recursion_limit();
    let value = <Value as serde::Deserialize>::deserialize(&mut de)?;
    de.end()?;
    Ok(value)
}

/// `parse`: the resolved tree of a source, includes expanded when
/// `opts.includes` is set (C2-A-106, C2-B-218).
///
/// # Errors
///
/// [`Error::Input`] for a source longer than its profile accepts.
pub fn parse<'a>(input: impl Into<Input<'a>>, opts: &Options) -> Result<Tree, Error> {
    Ok(parse_collecting(input.into(), opts, &mut Vec::new())?
        .0
        .with_positions(opts.positions))
}

/// [`parse`], adding the parse diagnostics to `diags` where the tree came
/// from the same pass; the flag says whether it did.
pub(super) fn parse_collecting(
    input: Input<'_>,
    opts: &Options,
    diags: &mut Vec<crate::diagnostic::Diagnostic>,
) -> Result<(Tree, bool), Error> {
    check_length(input.len(), opts)?;
    let top = opts.includes.as_ref().and_then(|i| i.file.clone());
    // The engine's own tree skips the reader checks, which cost about 70
    // times the parse (carve-rs#4336); a decoded tree still runs them.
    match input {
        Input::Bytes(bytes) if std::str::from_utf8(bytes).is_err() && opts.includes.is_some() => {
            let (json, document, sources) =
                crate::tree_parts_with_sources_bytes(bytes, opts, diags).ok_or_else(|| {
                    Error::Input {
                        profile: "source".into(),
                        limit: u32::MAX as usize,
                    }
                })?;
            Ok((
                Tree::parsed(document, json, top, sources, opts.heading_ids),
                true,
            ))
        }
        Input::Bytes(bytes) if std::str::from_utf8(bytes).is_err() => {
            let arena = Arena::new();
            let doc = crate::try_parse_resolved_bytes_in(bytes, opts, &arena)?;
            let tree = Tree::parsed(
                doc.owned(),
                None,
                top,
                std::collections::HashMap::new(),
                opts.heading_ids,
            );
            Ok((tree, false))
        }
        _ => match crate::tree_parts_with_sources(&input.text(), opts, diags) {
            Some((json, document, sources)) => Ok((
                Tree::parsed(document, json, top, sources, opts.heading_ids),
                true,
            )),
            None => Ok((Tree::read("", top)?, true)),
        },
    }
}

/// `parseWithDiagnostics`: the tree, the parse record and the count of
/// include entries held back past `include_diagnostics` (C2-T-024).
///
/// # Errors
///
/// As [`parse`].
pub fn parse_with_diagnostics<'a>(
    input: impl Into<Input<'a>>,
    opts: &Options,
) -> Result<Parsed, Error> {
    let mut parsed = parse_with_diagnostics_full(input, opts)?;
    parsed.tree = parsed.tree.with_positions(opts.positions);
    Ok(parsed)
}

pub(super) fn parse_with_diagnostics_full<'a>(
    input: impl Into<Input<'a>>,
    opts: &Options,
) -> Result<Parsed, Error> {
    let input = input.into();
    let mut found = Vec::new();
    let (tree, collected) = parse_collecting(input, opts, &mut found)?;
    if !collected {
        found = crate::parse_diagnostics(&input.text(), opts);
    }
    let (mut diagnostics, suppressed_diagnostics) = record::cap_includes(&found);
    // The resolver's byte-source path already reports original byte offsets.
    if !matches!(input, Input::Bytes(bytes) if opts.includes.is_some() && std::str::from_utf8(bytes).is_err())
    {
        input.remap(&mut diagnostics);
    }
    Ok(Parsed {
        tree,
        diagnostics,
        suppressed_diagnostics,
    })
}

/// `parseWithLayout` (C2-A-003): the tree, diagnostics and source layout.
///
/// # Errors
///
/// As [`parse_with_diagnostics`].
pub fn parse_with_layout<'a>(
    input: impl Into<Input<'a>>,
    opts: &Options,
) -> Result<ParsedLayout, Error> {
    parse_with_layout_for(&Carve::default(), input, opts)
}

pub(super) fn parse_with_layout_for<'a>(
    host: &Carve,
    input: impl Into<Input<'a>>,
    opts: &Options,
) -> Result<ParsedLayout, Error> {
    let input = input.into();
    let text = input.text();
    let source = text.as_ref();
    let parsed = host.parse_claiming(input, opts)?;
    let layout = SourceLayout::built(layout::build(source, &parsed.tree, input)?);
    Ok(ParsedLayout {
        tree: parsed.tree.with_positions(opts.positions),
        diagnostics: parsed.diagnostics,
        suppressed_diagnostics: parsed.suppressed_diagnostics,
        layout,
    })
}

/// `render`: the HTML of a source (C2-H-137).
///
/// # Errors
///
/// [`Error::Input`] for a source longer than its profile accepts;
/// [`Error::Render`] for a loss under `strictLosses`.
pub fn render<'a>(input: impl Into<Input<'a>>, opts: &Options) -> Result<String, Error> {
    let input = input.into();
    options::validate_render_options(opts)?;
    check_length(input.len(), opts)?;
    Ok(match input {
        Input::Text(s) => crate::try_render(s, opts)?,
        Input::Bytes(b) => crate::try_render_bytes(b, opts)?,
    })
}

/// `render` of a supplied tree, which is resolved anew (C2-A-135).
///
/// # Errors
///
/// [`Error::Render`] for a loss under `strictLosses`.
pub fn render_tree(tree: &Tree, opts: &Options) -> Result<String, Error> {
    options::validate_render_options(opts)?;
    Ok(crate::render_tree(tree.document(), opts)?)
}

/// `renderWithDiagnostics`: the HTML and the record of the parse and the
/// render.
///
/// # Errors
///
/// Input and option errors can refuse; a strict render loss returns an empty
/// HTML string and the error entries of the record.
pub fn render_with_diagnostics<'a>(
    input: impl Into<Input<'a>>,
    opts: &Options,
) -> Result<Rendered, Error> {
    let input = input.into();
    options::validate_render_options(opts)?;
    check_length(input.len(), opts)?;
    let rendered = crate::render_with_diagnostics(&input.text(), opts);
    let mut rendered = finish_render(rendered, opts, false)?;
    input.remap(&mut rendered.diagnostics);
    Ok(rendered)
}

/// `renderWithDiagnostics` of a supplied tree.
///
/// # Errors
///
/// As [`render_tree`].
pub fn render_tree_with_diagnostics(tree: &Tree, opts: &Options) -> Result<Rendered, Error> {
    options::validate_render_options(opts)?;
    let rendered = crate::render_tree_with_diagnostics(tree.document(), opts)?;
    finish_render(rendered, opts, false)
}

pub(super) fn finish_render(
    rendered: crate::Rendered,
    opts: &Options,
    refuse_loss: bool,
) -> Result<Rendered, Error> {
    let (mut diagnostics, suppressed) = record::cap_includes(&rendered.diagnostics);
    let (dropped, lost) = limit(
        opts,
        &mut diagnostics,
        &rendered.dropped_losses,
        refuse_loss,
    )?;
    Ok(Rendered {
        html: if opts.strict_losses && lost {
            String::new()
        } else {
            rendered.html
        },
        diagnostics,
        suppressed_diagnostics: suppressed + dropped,
    })
}

/// C2-H-204, C2-H-205, C2-H-130: leaves allowed losses out, keeps the first
/// `max_losses` of the others. Returns the number not kept and whether any
/// unallowed loss occurred. A source-only render may request the typed refusal.
pub(super) fn limit(
    opts: &Options,
    diagnostics: &mut Vec<Entry>,
    dropped: &[&str],
    refuse_loss: bool,
) -> Result<(usize, bool), Error> {
    let loss = |e: &Entry| e.channel == "render-loss";
    diagnostics.retain(|e| !(loss(e) && opts.allows(e.code.as_str())));
    let mut codes: Vec<String> = Vec::new();
    let mut kept = 0usize;
    let mut cut = dropped.len();
    diagnostics.retain_mut(|e| {
        if !loss(e) {
            return true;
        }
        codes.push(e.code.to_string());
        kept += 1;
        cut += usize::from(kept > opts.max_losses);
        if opts.strict_losses {
            e.severity = "error".into();
        }
        kept <= opts.max_losses
    });
    codes.extend(dropped.iter().map(|c| (*c).to_string()));
    if refuse_loss && opts.strict_losses && !codes.is_empty() {
        return Err(Error::Render { codes });
    }
    Ok((cut, !codes.is_empty()))
}

/// `lint`: the record of a lint run, parse entries and lint findings
/// (C2-W-103, C2-T-031).
///
/// # Errors
///
/// [`Error::Option`] for an unknown rule id, a setting other than `on` or
/// `off`, or an unknown platform (C2-W-109).
pub fn lint<'a>(input: impl LintArgument<'a>, opts: &LintOptions) -> Result<Vec<Entry>, Error> {
    lint_with_suppressed(input, opts).map(|(entries, _)| entries)
}

/// Lint entries with the count of include failures held back by C2-T-024.
///
/// # Errors
///
/// The same option errors as [`lint`].
pub fn lint_with_suppressed<'a>(
    input: impl LintArgument<'a>,
    opts: &LintOptions,
) -> Result<(Vec<Entry>, usize), Error> {
    input.lint_with_suppressed(opts)
}

/// `includeDependencies`: the include nodes of an expanded tree in tree
/// order (C2-N-083).
#[must_use]
pub fn include_dependencies(tree: &Tree) -> Vec<Dependency> {
    let arena = Arena::new();
    let doc = tree.document().in_arena(&arena);
    let mut out = Vec::new();
    crate::include::dependencies(doc.children, tree.top.as_deref(), &mut out);
    out
}

/// `encodeTree`: the JSON text of the bare tree (C2-A-012).
#[must_use]
pub fn encode_tree(tree: &Tree) -> String {
    if tree.canonical {
        return tree.json().to_string();
    }
    // serde_json's object map orders keys lexically without preserve_order.
    // Parsing the accepted tree removes input whitespace and insertion order.
    deep_json(tree.json()).map_or_else(
        |_| tree.json().to_string(),
        |value| crate::tree_number::to_string(&value),
    )
}

/// `encodeTree` with `positions` off or on.
#[must_use]
pub fn encode_tree_with(tree: &Tree, opts: EncodeOptions) -> String {
    if opts.positions {
        return encode_tree(tree);
    }
    let Ok(mut value) = crate::api::deep_json(tree.json()) else {
        return encode_tree(tree);
    };
    strip_positions(&mut value);
    crate::tree_number::to_string(&value)
}

pub(super) fn clear_node_positions(node: &mut crate::ast::owned::Node) {
    if let Some(pos) = node.pos_slot() {
        *pos = None;
    }
    node.for_each_child_mut(&mut clear_node_positions);
}

pub(super) fn strip_positions(value: &mut Value) {
    let mut pending = vec![value];
    while let Some(v) = pending.pop() {
        match v {
            Value::Object(map) => {
                if map.contains_key("type") {
                    map.remove("pos");
                }
                pending.extend(map.values_mut());
            }
            Value::Array(items) => pending.extend(items.iter_mut()),
            _ => {}
        }
    }
}

/// `encodeEnvelope`: the JSON text of the envelope of a tree (C2-A-012).
#[must_use]
pub fn encode_envelope(tree: &Tree) -> String {
    let document: Value = crate::api::deep_json(tree.json()).unwrap_or(Value::Null);
    let version = document.get("astVersion").cloned().unwrap_or(Value::Null);
    let extensions = document
        .get("extensions")
        .map(|e| format!(r#","extensions":{e}"#))
        .unwrap_or_default();
    format!(
        r#"{{"astVersion":{version}{extensions},"document":{}}}"#,
        tree.json()
    )
}

/// `validateLayout` (C2-L-058): reads a version-2 source-layout record
/// independently of a tree and returns it as a [`SourceLayout`].
///
/// # Errors
///
/// [`Error::Layout`] with a JSON Pointer to the rejected field.
pub fn validate_layout(layout: Value) -> Result<SourceLayout, Error> {
    layout::validate(&layout)?;
    Ok(SourceLayout::built(layout))
}
