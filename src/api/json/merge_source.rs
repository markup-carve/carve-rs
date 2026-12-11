//! JSON boundary adapters for typed merge and source patch operations.

use super::{CallOptions, Carve, Error, Source, Tree, Value, input, source, tree_value};
use crate::api::{self, MergeResult, SourcePatchResult};
use serde_json::json;

pub(super) fn call(
    host: &Carve,
    name: &str,
    req: &Value,
    options: &CallOptions,
) -> Result<Value, Error> {
    match name {
        "mergeTree" => merge_tree(host, req, options),
        "createSourcePatch" => create_source_patch(host, req, options),
        "applySourcePatch" => apply_source_patch(req),
        "formatSourcePatch" => format_source_patch(req, options),
        _ => Err(Error::option("call", "unknown merge or source patch call")),
    }
}

fn tree_at(req: &Value, key: &str) -> Result<Tree, Error> {
    req.get(key)
        .ok_or_else(|| Error::option(key, "a tree is required"))
        .and_then(Tree::from_value)
}

fn declarations(host: &Carve, options: &CallOptions) -> Vec<api::ExtensionDeclaration> {
    options
        .extensions
        .iter()
        .filter_map(|name| host.extensions.declaration(name))
        .collect()
}

fn merge_tree(host: &Carve, req: &Value, options: &CallOptions) -> Result<Value, Error> {
    let declarations = declarations(host, options);
    let result = api::merge_tree(
        &tree_at(req, "base")?,
        &tree_at(req, "ours")?,
        &tree_at(req, "theirs")?,
        &api::TreeReadOptions {
            extensions: &declarations,
            ..Default::default()
        },
    )?;
    Ok(match result {
        MergeResult::Merged(tree) => json!({
            "status":"merged", "tree":tree_value(&tree), "conflicts":[]
        }),
        MergeResult::Conflicted(conflicts) => json!({
            "status":"conflicted", "tree":null, "conflicts":conflicts
        }),
    })
}

fn create_source_patch(host: &Carve, req: &Value, options: &CallOptions) -> Result<Value, Error> {
    let raw = req
        .get("snapshot")
        .ok_or_else(|| Error::option("snapshot", "a source snapshot is required"))?;
    let source = source(raw)?;
    let bytes = match &source {
        Source::Text(text) => text.as_bytes(),
        Source::Bytes(bytes) => bytes,
    };
    let mut parsed = api::parse_with_layout(input(&source), &options.options.parse_options())?;
    if let Some(tree) = raw.get("tree") {
        parsed.tree = Tree::from_value(tree)?;
    }
    if let Some(layout) = raw.get("layout") {
        parsed.layout = api::SourceLayout::from(layout.clone());
    }
    let snapshot =
        api::SourceSnapshot::from_parts(bytes, parsed, &options.options.parse_options())?;
    let target = tree_at(req, "targetTree")?;
    let declarations = declarations(host, options);
    let read = api::TreeReadOptions {
        extensions: &declarations,
        ..Default::default()
    };
    let result = api::create_source_patch(&snapshot, &target, &read)?;
    Ok(json!(result))
}

fn apply_source_patch(req: &Value) -> Result<Value, Error> {
    let wire = req
        .get("patch")
        .ok_or_else(|| Error::option("patch", "a source patch is required"))?;
    let patch = api::read_source_patch(wire)?;
    match source(req)? {
        Source::Text(text) => Ok(json!({
            "source": api::apply_source_patch(&text, &patch)?
        })),
        Source::Bytes(bytes) => Ok(json!({
            "sourceBytes": api::apply_source_patch(&bytes, &patch)?
        })),
    }
}

fn format_source_patch(req: &Value, options: &CallOptions) -> Result<Value, Error> {
    let source = source(req)?;
    let bytes = match &source {
        Source::Text(text) => text.as_bytes(),
        Source::Bytes(bytes) => bytes,
    };
    let result: SourcePatchResult = api::format_source_patch(bytes, &options.format)?;
    Ok(json!(result))
}
