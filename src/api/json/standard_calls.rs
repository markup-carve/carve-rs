//! JSON facade calls for source lint, format, parse, and tree operations.

use super::{CallOptions, Carve, EncodeOptions, Error, Map, Reply, Value};
use super::{dependencies, entries, input, source, tree, tree_value};
use serde_json::json;

pub(super) fn lint_call(req: &Value, opts: &CallOptions) -> Result<Value, Error> {
    let bytes = source(req)?;
    let result = super::super::lint(input(&bytes), &opts.lint)?;
    Ok(json!({
        "diagnostics": entries(&result.diagnostics),
        "suppressedDiagnostics": result.suppressed_diagnostics,
    }))
}

pub(super) fn format_call(
    host: &Carve,
    name: &str,
    req: &Value,
    opts: &CallOptions,
) -> Result<Value, Error> {
    let bytes = source(req)?;
    let written = host.format_with_diagnostics(input(&bytes), &opts.format)?;
    if name == "format" {
        super::super::refuse_losses(written.clone())?;
    }
    let mut reply = Map::new();
    reply.insert("source".into(), written.source.into());
    reply.insert("diagnostics".into(), entries(&written.diagnostics));
    // As in the answer of `writeWithDiagnostics`, no key means 0.
    if written.suppressed_diagnostics > 0 {
        reply.insert(
            "suppressedDiagnostics".into(),
            written.suppressed_diagnostics.into(),
        );
    }
    Ok(reply.into())
}

pub(super) fn tree_call(host: &Carve, name: &str, req: &Value) -> Result<Value, Error> {
    let extensions = host.declarations();
    if name == "decodeTree" {
        let annotations = parse_annotations(req)?;
        let text = req
            .get("json")
            .and_then(Value::as_str)
            .ok_or_else(|| Error::option("json", "decodeTree takes json text"))?;
        return Ok(
            json!({ "tree": tree_value(&super::super::decode_tree(text, &super::super::TreeReadOptions {
            annotations: annotations.as_ref(),
            extensions: &extensions,
        })?) }),
        );
    }
    let mut tree = tree(host, req)?;
    tree.set_file(req.get("file").and_then(Value::as_str).map(str::to_string));
    Ok(match name {
        "validateTree" => {
            let annotations = parse_annotations(req)?;
            super::super::validate_tree(
                &tree,
                &super::super::TreeReadOptions {
                    annotations: annotations.as_ref(),
                    extensions: &extensions,
                },
            )?;
            json!({})
        }
        "encodeTree" => json!({ "json": super::super::encode_tree(&tree) }),
        "encodeEnvelope" => json!({ "json": super::super::encode_envelope(&tree) }),
        _ => json!({ "dependencies": dependencies(&tree) }),
    })
}

fn parse_annotations(req: &Value) -> Result<Option<super::super::AnnotationRanges>, Error> {
    req.get("annotations")
        .cloned()
        .map(super::super::AnnotationRanges::from_value)
        .transpose()
}

pub(super) fn parse_call(
    host: &Carve,
    name: &str,
    req: &Value,
    opts: &CallOptions,
) -> Result<Reply, Error> {
    let bytes = source(req)?;
    let positions = req
        .get("positions")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    if name == "parseWithLayout" {
        let parsed = super::super::parse_with_layout_for(host, input(&bytes), &opts.options)?;
        let mut out = Map::new();
        out.insert("diagnostics".into(), entries(&parsed.diagnostics));
        out.insert(
            "suppressedDiagnostics".into(),
            parsed.suppressed_diagnostics.into(),
        );
        out.insert("layout".into(), parsed.layout.into_value());
        let encoded =
            super::super::encode_tree_with(&parsed.tree, EncodeOptions { positions: true });
        return Ok(Reply::Tree(out, encoded));
    }
    let mut out = Map::new();
    let tree = if name == "parseWithDiagnostics" {
        let parsed = host.parse_with_diagnostics(input(&bytes), &opts.options.parse_options())?;
        out.insert("diagnostics".into(), entries(&parsed.diagnostics));
        out.insert(
            "suppressedDiagnostics".into(),
            parsed.suppressed_diagnostics.into(),
        );
        parsed.tree
    } else {
        host.parse(input(&bytes), &opts.options.parse_options())?
    };
    let encoded = super::super::encode_tree_with(&tree, EncodeOptions { positions });
    Ok(Reply::Tree(out, encoded))
}

pub(super) fn with_extensions(host: &Carve, opts: &CallOptions) -> Result<Carve, Error> {
    let mut enabled = host.clone();
    for ext in &opts.extensions {
        if ext == "carve.tab" {
            // A member of tabs, not a separately registered bundle.
            if opts.renderers.contains(ext) {
                return Err(Error::option(
                    "renderers",
                    "carve.tab has no standalone renderer",
                ));
            }
            continue;
        }
        if let (true, Some(quotes)) = (ext == "carve.smartQuotes", &opts.smart_quotes) {
            enabled.register(super::super::extensions::smart_quotes(quotes.clone()))?;
        } else if ext == "carve.codeGroup" && opts.code_group_aria {
            enabled.register(super::super::extensions::code_group(
                super::super::extensions::CodeGroupOptions {
                    mode: super::super::extensions::CodeGroupMode::Aria,
                    ..Default::default()
                },
            ))?;
        } else {
            let mut standard =
                super::super::StandardOptions::new().with_renderer(opts.renderers.contains(ext));
            if opts.tabs_aria {
                standard = standard.with_tabs_mode(super::super::extensions::TabsMode::Aria);
            }
            enabled.enable_standard(ext.parse()?, standard)?;
        }
    }
    enable_member_renderers(&mut enabled, opts)?;
    Ok(enabled)
}

/// C2-X-072: `carve.glossary` registers `carve.term` with it, so `renderers`
/// may name a member that an enabled extension brought.
fn enable_member_renderers(enabled: &mut Carve, opts: &CallOptions) -> Result<(), Error> {
    for ext in &opts.renderers {
        if opts.extensions.contains(ext) {
            continue;
        }
        let standard = ext.parse::<super::super::StandardExtension>().is_ok();
        if !standard || !enabled.enable_member_renderer(ext) {
            return Err(Error::option(
                "renderers",
                format!("{ext} is not among the enabled extensions"),
            ));
        }
    }
    Ok(())
}
