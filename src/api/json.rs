//! The JSON boundary: one request in, one response out, for bindings
//! (`PyO3`, `magnus`, `wasm-bindgen`) and for hosts that run the WASI command
//! `carve call`. Names are the `tooling.md` spellings.
//!
//! A request is an object: `call`, the call name; `source` (text) or
//! `sourceBytes` (a list of byte values) for calls that read Carve source;
//! `tree` (a tree as a JSON value) for calls that read a tree, and for
//! `render` instead of a source; `json` (text) for `decodeTree`; `options`,
//! an object of the options of `data/options.json`; `positions` (default
//! true) for parse calls. Both writer calls take the settings of their
//! target (Carve source by default, HTML, Markdown, plain text or ANSI).
//! With Carve source as the target they also take `layout`, the sidecar of
//! `parseWithLayout`.
//! Render calls also take the conformance harness’s `host.documentTransforms`.
//!
//! The response is `{"ok": RESULT}` or `{"error": {"name", "category",
//! "status", "message"}}`, the error row of C2-T-040.
//!
//! ```
//! let out = carve::api::json::call(r#"{"call":"render","source":"Hi *there*"}"#);
//! assert_eq!(out, r#"{"ok":{"html":"<p>Hi <strong>there</strong></p>"}}"#);
//! ```
use super::{
    Carve, EncodeOptions, Entry, Error, Includes, Input, Tree,
    options::{CallOptions, WriterOperation, WriterTarget},
};
use serde_json::{Map, Value, json};
mod depth;
pub(in crate::api) use depth::{json_depth, string_end};
mod error_reply;
mod merge_source;
mod reversible;
mod standard_calls;
mod table;
mod writer;
use standard_calls::{format_call, lint_call, parse_call, tree_call, with_extensions};

/// Runs one request and returns the response JSON text.
#[must_use]
pub fn call(request: &str) -> String {
    depth::call_in(request, None)
}

/// Runs one request as [`call`] does, with `includes` as the value of the
/// `includes` option (C2-N-003): a host resolver, which JSON text has no form
/// for. A request whose options also name `includes` is refused.
#[must_use]
pub fn call_with_includes(request: &str, includes: Includes) -> String {
    depth::call_in(request, Some(includes))
}

fn call_read(request: &str, includes: Option<Includes>) -> String {
    let mut de = serde_json::Deserializer::from_str(request);
    // A tree in a request nests past serde_json's default limit of 128.
    de.disable_recursion_limit();
    let parsed =
        <Value as serde::Deserialize>::deserialize(&mut de).and_then(|v| de.end().map(|()| v));
    let view = parsed
        .as_ref()
        .is_ok_and(|req| req.get("call").and_then(Value::as_str) == Some("renderView"));
    let respond = || respond(request, parsed, includes);
    if view {
        // The view is also written and dropped once per level.
        super::deep_view::on_deep_stack(|| Ok(respond())).unwrap_or_else(|e| failed(&e))
    } else {
        respond()
    }
}

fn failed(e: &Error) -> String {
    json!({ "error": error_reply::encode(e) }).to_string()
}

fn respond(request: &str, parsed: serde_json::Result<Value>, includes: Option<Includes>) -> String {
    let response = match (lost_tree_number(request, parsed.as_ref().ok()), parsed) {
        (Some(lost), _) => Err(lost),
        (None, Ok(req)) => match limits(&req) {
            Ok(l) => crate::snippet::expand::with_limits(l, || {
                host(&req).and_then(|h| dispatch(&h, &req, includes))
            }),
            Err(e) => Err(e),
        },
        (None, Err(e)) => Err(Error::option("request", format!("invalid JSON: {e}"))),
    };
    match response {
        Ok(Reply::Value(result)) => {
            // A copy of a deep result would recurse once per level.
            format!(r#"{{"ok":{}}}"#, crate::api::value_json(&result))
        }
        Ok(Reply::Tree(fields, tree)) => with_tree(fields, &tree),
        Err(e) => failed(&e),
    }
}

/// C2-A-219: a number of a supplied tree, or of a patch that writes into
/// one, that `serde_json` would round, read from the request text before it
/// does. Text that does not parse names no call, so every tree is read.
fn lost_tree_number(request: &str, req: Option<&Value>) -> Option<Error> {
    let members: &[&str] = match req.map(|r| r.get("call").and_then(Value::as_str)) {
        None => &["/tree", "/a", "/b"],
        Some(Some("diffTree" | "createReversibleTreePatch" | "summarizeTreeChanges")) => {
            &["/a", "/b"]
        }
        Some(Some("applyPatch" | "applyReversibleTreePatch")) => &["/tree", "/patch"],
        Some(Some("mergeTree")) => &["/base", "/ours", "/theirs"],
        Some(Some("createSourcePatch")) => &["/snapshot/tree", "/targetTree"],
        Some(Some(
            "render"
            | "renderWithDiagnostics"
            | "renderView"
            | "write"
            | "writeWithDiagnostics"
            | "migrateTree"
            | "treeFingerprint"
            | "validateTree"
            | "encodeTree"
            | "encodeEnvelope"
            | "includeDependencies"
            | "assessTablePreservation"
            | "renderWithTablePreservation",
        )) => &["/tree"],
        Some(_) => &[],
    };
    let member = |path: &str| {
        members.iter().copied().find(|t| {
            path.strip_prefix(t)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        })
    };
    if req.is_some_and(|r| members.iter().all(|t| r.pointer(t).is_none())) {
        return None;
    }
    let crate::tree_number::Scan::Lost(path) =
        crate::tree_number::scan(request, usize::MAX, |path| member(path).is_some())
    else {
        return None;
    };
    let at = member(&path).unwrap_or("");
    let inner = path.get(at.len()..).unwrap_or("").to_string();
    let lost = "number does not keep its value as binary64";
    Some(if at != "/patch" {
        Error::Tree(crate::reader::lost_number(&inner))
    } else if req.and_then(|r| r.get("call")).and_then(Value::as_str)
        == Some("applyReversibleTreePatch")
    {
        Error::reversible_patch(inner, super::ReversiblePatchReason::InvalidPatch, lost)
    } else {
        Error::patch(inner, super::PatchErrorReason::InvalidOperation, lost)
    })
}

/// The exit status of a response of [`call`]: 0 for `ok`, else the status
/// of its category.
#[must_use]
pub fn status(response: &str) -> i32 {
    serde_json::from_str::<Value>(response)
        .ok()
        .and_then(|v| v.pointer("/error/status").and_then(Value::as_i64))
        .and_then(|n| i32::try_from(n).ok())
        .unwrap_or(0)
}

/// A result, or the members of a parse result and its tree as the JSON text
/// the engine wrote: reading that text into a `Value` only to write it again
/// cost several times the parse (carve-rs#4336).
enum Reply {
    Value(Value),
    Tree(Map<String, Value>, String),
}

fn with_tree(fields: Map<String, Value>, tree: &str) -> String {
    let head = Value::Object(fields).to_string();
    let mut out = String::with_capacity(tree.len() + head.len() + 16);
    out.push_str(r#"{"ok":"#);
    out.push_str(&head[..head.len() - 1]);
    if head.len() > 2 {
        out.push(',');
    }
    // `tree` sorts after every other member, as the map would place it.
    out.push_str(r#""tree":"#);
    out.push_str(tree);
    out.push_str("}}");
    out
}

fn dispatch(host: &Carve, req: &Value, includes: Option<Includes>) -> Result<Reply, Error> {
    let name = req
        .get("call")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::option("call", "the request names no call"))?;
    // The option reader is chosen before the settings are validated.
    let call = Call::named(name, req)?;
    let mut opts = call.options(name, req)?;
    host_includes(&mut opts, name, req, includes)?;
    let enabled;
    let host = if opts.extensions.is_empty() && opts.renderers.is_empty() {
        host
    } else {
        enabled = with_extensions(host, &opts)?;
        &enabled
    };
    match call {
        Call::Write(call) => {
            opts.write.layout = supplied_layout(req);
            let written = call.run(host, &tree(host, req)?, &opts)?;
            Ok(Reply::Value(write_reply(&written)))
        }
        Call::Table(call) => call.run(host, req, &opts).map(Reply::Value),
        Call::Other => other_call(host, name, req, &opts),
    }
}

/// The calls with their own option reader, decoded once for it and the run.
enum Call {
    Write(writer::Call),
    Table(table::Call),
    Other,
}

impl Call {
    fn named(name: &str, req: &Value) -> Result<Self, Error> {
        if let Some(call) = writer_call(name, req)? {
            return Ok(Self::Write(call));
        }
        Ok(table::Call::named(name, req)?.map_or(Self::Other, Self::Table))
    }

    fn options(&self, name: &str, req: &Value) -> Result<CallOptions, Error> {
        match self {
            Self::Write(call) => super::options::writer_from_json(
                WriterOperation::Write(call.mode),
                call.target,
                req.get("options"),
            ),
            Self::Table(call) => call.options(req),
            Self::Other => super::options::from_json(name, req.get("options")),
        }
    }
}

fn other_call(host: &Carve, name: &str, req: &Value, opts: &CallOptions) -> Result<Reply, Error> {
    if matches!(name, "parse" | "parseWithDiagnostics" | "parseWithLayout") {
        return parse_call(host, name, req, opts);
    }
    match name {
        "render" | "renderWithDiagnostics" | "renderView" => render_call(host, name, req, opts),
        "lint" => lint_call(req, opts),
        "format" | "formatWithDiagnostics" => format_call(host, name, req, opts),
        "mergeTree" | "createSourcePatch" | "applySourcePatch" | "formatSourcePatch" => {
            merge_source::call(host, name, req, opts)
        }
        "importDocument" => import_call(host, req, opts),
        "migrateTree" => migrate_call(req),
        _ => helper_call(host, name, req, opts),
    }
    .map(Reply::Value)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct WriterReply<'a> {
    output: &'a str,
    diagnostics: &'a [Entry],
    #[serde(skip_serializing_if = "Option::is_none")]
    suppressed_diagnostics: Option<std::num::NonZeroUsize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    preservation: Option<&'a super::TablePreservationReport>,
}

/// The host resolver of [`call_with_includes`] as the `includes` option of the stages that read it.
fn host_includes(
    opts: &mut CallOptions,
    name: &str,
    req: &Value,
    includes: Option<Includes>,
) -> Result<(), Error> {
    let Some(includes) = includes else {
        return Ok(());
    };
    super::options::refuse_format_includes(name)?;
    if req.pointer("/options/includes").is_some() {
        return Err(Error::option(
            "includes",
            "the request names includes and the host passes a resolver",
        ));
    }
    opts.options.includes = Some(includes);
    opts.lint.includes.clone_from(&opts.options.includes);
    Ok(())
}

/// The calls that read no source as a document: the tree calls, the patch
/// calls, `headingId` and `positionOf`.
fn helper_call(host: &Carve, name: &str, req: &Value, opts: &CallOptions) -> Result<Value, Error> {
    match name {
        "diffTree"
        | "applyPatch"
        | "createReversibleTreePatch"
        | "applyReversibleTreePatch"
        | "summarizeTreeChanges"
        | "sourceFingerprint"
        | "treeFingerprint" => patch_call(host, name, req),
        "headingId" => heading_id_call(req, opts),
        "positionOf" => position_call(req),
        _ => tree_call(host, name, req),
    }
}

fn writer_call(name: &str, req: &Value) -> Result<Option<writer::Call>, Error> {
    let mode = match name {
        "write" => writer::Mode::Write,
        "writeWithDiagnostics" => writer::Mode::WithDiagnostics,
        _ => return Ok(None),
    };
    let target = match req.get("target") {
        None => WriterTarget::Carve,
        Some(Value::String(name)) => WriterTarget::named(name)?,
        Some(_) => return Err(Error::option("target", "expected a writer name")),
    };
    Ok(Some(writer::Call { mode, target }))
}

/// The sidecar of a writer call; the Carve writer validates it.
fn supplied_layout(req: &Value) -> Option<super::SourceLayout> {
    req.get("layout")
        .filter(|layout| !layout.is_null())
        .map(|layout| layout.clone().into())
}

fn write_reply(written: &super::WriterResult) -> Value {
    json!(WriterReply {
        output: &written.output,
        diagnostics: &written.diagnostics,
        suppressed_diagnostics: std::num::NonZeroUsize::new(written.suppressed_diagnostics),
        preservation: None,
    })
}

fn render_call(host: &Carve, name: &str, req: &Value, opts: &CallOptions) -> Result<Value, Error> {
    let o = &opts.options;
    if req.get("tree").is_some() {
        let tree = tree(host, req)?;
        if name == "renderView" {
            return view_reply(&host.render_view_tree(&tree, o)?);
        }
        if name == "render" {
            return Ok(json!({ "html": host.render_tree(&tree, o)? }));
        }
        return Ok(rendered(&host.render_tree_with_diagnostics(&tree, o)?));
    }
    let bytes = source(req)?;
    if name == "renderView" {
        return view_reply(&host.render_view(input(&bytes), o)?);
    }
    if name == "render" {
        return Ok(json!({ "html": host.render(input(&bytes), o)? }));
    }
    Ok(rendered(&host.render_with_diagnostics(input(&bytes), o)?))
}

fn view_reply(view: &super::RenderView) -> Result<Value, Error> {
    let tree = view
        .to_value()
        .map_err(|e| Error::option("renderView", e.to_string()))?;
    Ok(Value::Object(Map::from_iter([("tree".to_string(), tree)])))
}

/// `host.limits` of the conformance harness (conformance/README.md): the
/// snippet limits and the derived-text budget of one case; no Carve option.
fn limits(req: &Value) -> Result<crate::snippet::expand::Limits, Error> {
    let mut out = crate::snippet::expand::Limits::default();
    let Some(spec) = req.get("host").and_then(|h| h.get("limits")) else {
        return Ok(out);
    };
    let Some(spec) = spec.as_object() else {
        return Err(Error::option("limits", "not an object"));
    };
    for (key, value) in spec {
        let n = value
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .ok_or_else(|| Error::option("limits", format!("{key} is not a count")))?;
        match key.as_str() {
            "snippetDepth" => out.depth = Some(n),
            "snippetNodes" => out.nodes = Some(n),
            "derivedTextBytes" => out.derived = Some(n),
            _ => return Err(Error::option("limits", format!("unknown field {key}"))),
        }
    }
    Ok(out)
}

/// The conformance harness's `host.documentTransforms`, a list of `{name, after, insert}` or `{name, after, setLevel}`
/// that inserts the node `insert` after the node at the pointer `after`, in
/// order (C2-X-053). `name` is the qualified name of the inserted extension.
fn host(req: &Value) -> Result<Carve, Error> {
    let mut host = Carve::default();
    let Some(spec) = req.get("host") else {
        return Ok(host);
    };
    let Some(spec) = spec.as_object() else {
        return Err(Error::option("host", "the host is not an object"));
    };
    for (key, list) in spec {
        if key == "limits" {
            continue;
        }
        if key != "documentTransforms" {
            return Err(Error::option("host", format!("unknown field {key}")));
        }
        let Some(list) = list.as_array() else {
            return Err(Error::option("documentTransforms", "not a list"));
        };
        for item in list {
            let text = |k: &str| {
                item.get(k)
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .ok_or_else(|| {
                        Error::option("documentTransforms", format!("{k} is missing or not text"))
                    })
            };
            let node = item.get("insert").filter(|n| n.is_object()).cloned();
            let set_level = item.get("setLevel").and_then(Value::as_i64);
            let set_value = item
                .get("setValue")
                .and_then(Value::as_str)
                .map(str::to_string);
            if usize::from(node.is_some())
                + usize::from(set_level.is_some())
                + usize::from(set_value.is_some())
                != 1
            {
                return Err(Error::option(
                    "documentTransforms",
                    "provide insert, setLevel or setValue",
                ));
            }
            let version = node
                .as_ref()
                .and_then(|n| n.get("version"))
                .and_then(Value::as_str)
                .unwrap_or("1")
                .to_string();
            let after = text("after")?;
            let transform: Box<dyn super::extension::EngineTransform> = if let Some(node) = node {
                Box::new(super::extension::InsertTransform { after, node })
            } else if let Some(value) = set_value {
                Box::new(super::extension::SetValueTransform { after, value })
            } else {
                Box::new(super::extension::SetLevelTransform {
                    after,
                    level: set_level.unwrap_or(1),
                })
            };
            let mut extension =
                super::Extension::new(super::ExtensionDeclaration::new(text("name")?, version));
            extension.transform = Some(super::extension::engine_transform(transform));
            host.register_extension(extension)?;
        }
    }
    Ok(host)
}

/// C2-M-001: `source` is the input, `from` names its format (`html`,
/// `markdown`, `gfm`, `djot` or `bbcode`); `rawHtml` and `strictLosses` are options.
fn import_call(host: &Carve, req: &Value, opts: &CallOptions) -> Result<Value, Error> {
    let format = match req.get("from").and_then(Value::as_str) {
        Some(name) => super::ImportFormat::from_name(name)
            .ok_or_else(|| Error::option("from", format!("unknown value \"{name}\"")))?,
        None => {
            return Err(Error::option(
                "from",
                "importDocument takes from: html, markdown, gfm, djot or bbcode",
            ));
        }
    };
    let input = req
        .get("source")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::option("source", "importDocument takes the input as source text"))?;
    if format != super::ImportFormat::Html
        && req
            .get("options")
            .and_then(|v| v.get("alignmentClasses"))
            .is_some()
    {
        return Err(Error::option("alignmentClasses", "HTML only"));
    }
    // C2-T-076: refused when given, a default value too.
    if format == super::ImportFormat::Bbcode
        && let Some(given) = req.get("options").and_then(Value::as_object)
        && let Some(name) = ["rawHtml", "labels", "adapter", "listTable"]
            .into_iter()
            .find(|name| given.contains_key(*name))
    {
        return Err(Error::option(name, "HTML only"));
    }
    if opts.max_nodes.is_some() && format != super::ImportFormat::Html {
        return Err(Error::option("maxNodes", "HTML only"));
    }
    if opts.max_depth.is_some() && format != super::ImportFormat::Html {
        return Err(Error::option("maxDepth", "HTML only"));
    }
    let settings = super::ImportOptions {
        from: format,
        raw_html: opts.options.raw_html,
        strict_losses: opts.options.strict_losses,
        adapter: opts.adapter,
        list_table: opts.list_table,
        alignment_classes: opts.alignment_classes.clone(),
        math: opts.math,
        labels: (format == super::ImportFormat::Html).then(|| opts.options.labels.clone()),
        allow_losses: opts.options.allow_losses.clone(),
        max_losses: opts.options.max_losses,
        max_nodes: opts.max_nodes,
        max_depth: opts.max_depth,
        dialect: opts.dialect,
        preserve_heading_ids: opts.preserve_heading_ids.clone(),
    };
    let imported = host.import_document_flat(input, &settings)?;
    Ok(json!({
        "tree": tree_value(&imported.tree),
        "source": imported.source,
        "diagnostics": entries(&imported.diagnostics),
        "suppressedDiagnostics": imported.suppressed_diagnostics,
    }))
}
fn rendered(r: &super::RenderResult) -> Value {
    json!({
        "html": r.html,
        "diagnostics": entries(&r.diagnostics),
        "suppressedDiagnostics": r.suppressed_diagnostics,
    })
}

/// The source of a request: `source` text or `sourceBytes`.
fn source(req: &Value) -> Result<Source, Error> {
    if let Some(text) = req.get("source").and_then(Value::as_str) {
        return Ok(Source::Text(text.to_string()));
    }
    let Some(items) = req.get("sourceBytes").and_then(Value::as_array) else {
        return Err(Error::option(
            "source",
            "the call takes source or sourceBytes",
        ));
    };
    items
        .iter()
        .map(|b| b.as_u64().and_then(|n| u8::try_from(n).ok()))
        .collect::<Option<Vec<u8>>>()
        .map(Source::Bytes)
        .ok_or_else(|| Error::option("sourceBytes", "an item is not a byte value"))
}

enum Source {
    Text(String),
    Bytes(Vec<u8>),
}

fn input(s: &Source) -> Input<'_> {
    match s {
        Source::Text(t) => Input::Text(t),
        Source::Bytes(b) => Input::Bytes(b),
    }
}

/// The tree of a request, read with the extensions of the call as the registered ones (C2-T-005).
fn tree(host: &Carve, req: &Value) -> Result<Tree, Error> {
    let value = req
        .get("tree")
        .ok_or_else(|| Error::option("tree", "the call takes a tree"))?;
    Tree::from_value_with(value, &host.declarations())
}

/// The trees `a` and `b` of a request.
fn tree_pair(req: &Value, known: &[super::ExtensionDeclaration]) -> Result<(Tree, Tree), Error> {
    let a = req.get("a").ok_or_else(|| Error::option("a", "required"))?;
    let b = req.get("b").ok_or_else(|| Error::option("b", "required"))?;
    Ok((
        Tree::from_value_with(a, known)?,
        Tree::from_value_with(b, known)?,
    ))
}

fn tree_value(tree: &Tree) -> Value {
    crate::api::deep_json(&super::encode_tree(tree)).unwrap_or(Value::Null)
}

fn entries(list: &[Entry]) -> Value {
    serde_json::to_value(list).unwrap_or_else(|_| Value::Array(Vec::new()))
}

/// C2-T-022: `path`, `from`, `file` and `read` of each dependency.
fn dependencies(tree: &Tree) -> Value {
    super::include_dependencies(tree)
        .into_iter()
        .map(|d| {
            let mut m = Map::new();
            m.insert("path".into(), d.path.into());
            if let Some(from) = d.from {
                m.insert("from".into(), from.into());
            }
            m.insert("read".into(), d.file.is_some().into());
            if let Some(file) = d.file {
                m.insert("file".into(), file.into());
            }
            Value::Object(m)
        })
        .collect()
}

/// `diffTree` (`a`, `b`), `applyPatch` (`tree`, `patch`, `fingerprint`),
/// `sourceFingerprint` (`source` or `sourceBytes`) and `treeFingerprint`.
fn patch_call(host: &Carve, name: &str, req: &Value) -> Result<Value, Error> {
    Ok(match name {
        "diffTree" => {
            let (a, b) = tree_pair(req, &host.declarations())?;
            let patch = super::diff_tree(&a, &b)?;
            Value::Object(std::iter::once(("patch".to_owned(), patch.into_value())).collect())
        }
        "applyPatch" => apply_patch_call(host, req)?,
        "createReversibleTreePatch" | "applyReversibleTreePatch" | "summarizeTreeChanges" => {
            reversible_patch_call(host, name, req)?
        }
        "sourceFingerprint" => {
            let bytes = source(req)?;
            let raw = match &bytes {
                Source::Text(t) => t.as_bytes(),
                Source::Bytes(b) => b.as_slice(),
            };
            json!({ "fingerprint": super::source_fingerprint(raw) })
        }
        _ => json!({ "fingerprint": super::tree_fingerprint(&tree(host, req)?) }),
    })
}

fn reversible_patch_call(host: &Carve, name: &str, req: &Value) -> Result<Value, Error> {
    let extensions = host.declarations();
    let read = super::TreeReadOptions {
        extensions: &extensions,
        ..super::TreeReadOptions::default()
    };
    match name {
        "createReversibleTreePatch" => {
            let (a, b) = tree_pair(req, &extensions)?;
            Ok(json!({"patch": super::create_reversible_tree_patch(&a, &b, &read)?}))
        }
        "summarizeTreeChanges" => {
            let (a, b) = tree_pair(req, &extensions)?;
            Ok(json!({"changes": super::summarize_tree_changes(&a, &b, &read)?}))
        }
        _ => reversible::apply(host, req),
    }
}

fn apply_patch_call(host: &Carve, req: &Value) -> Result<Value, Error> {
    let fingerprint = match req.get("fingerprint") {
        None => None,
        Some(v) => Some(
            v.as_str()
                .ok_or_else(|| Error::option("fingerprint", "not text"))?,
        ),
    };
    let extensions = host.declarations();
    let patched = super::patch::apply_operations(
        &tree(host, req)?,
        super::patch::operations(req.get("patch"))?,
        &super::PatchOptions {
            fingerprint,
            read: super::TreeReadOptions {
                extensions: &extensions,
                ..super::TreeReadOptions::default()
            },
        },
    )?;
    Ok(json!({ "tree": tree_value(&patched) }))
}

/// `headingId`: `text` and the option `headingIds`; `id` is null under `off`.
fn heading_id_call(req: &Value, opts: &CallOptions) -> Result<Value, Error> {
    if let Some(other) = req
        .get("options")
        .and_then(Value::as_object)
        .and_then(|m| m.keys().find(|k| *k != "headingIds"))
    {
        return Err(Error::unread_option(
            other,
            "the call headingId does not read it",
        ));
    }
    let text = req
        .get("text")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::option("text", "not a string"))?;
    Ok(json!({ "id": super::heading_id(text, opts.options.heading_ids) }))
}

/// `positionOf` (C2-T-041): `source` or `sourceBytes`, and `offset`.
fn position_call(req: &Value) -> Result<Value, Error> {
    let bytes = source(req)?;
    let offset = req
        .get("offset")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| {
            Error::option(
                "offset",
                format!(
                    "{} is no offset into the source",
                    req.get("offset")
                        .map_or_else(|| "undefined".into(), Value::to_string)
                ),
            )
        })?;
    let p = super::position_of(input(&bytes), offset)?;
    Ok(json!({ "line": p.line, "column": p.column }))
}

/// `migrateTree` (C2-A-178, C2-A-180): `tree`, a 1.x or draft tree or
/// envelope, and the optional `source` its offsets count.
fn migrate_call(req: &Value) -> Result<Value, Error> {
    let tree = req
        .get("tree")
        .ok_or_else(|| Error::option("tree", "the call takes a tree"))?;
    let source = match req.get("source") {
        None => None,
        Some(v) => Some(
            v.as_str()
                .ok_or_else(|| Error::option("source", "not text"))?
                .to_string(),
        ),
    };
    let json = tree
        .as_str()
        .map_or_else(|| tree.to_string(), str::to_owned);
    let migrated = super::migrate_tree(&json, &super::MigrateOptions { source })?;
    let mut out = json!({
        "tree": tree_value(&migrated.tree),
        "diagnostics": entries(&migrated.diagnostics),
        "layout": migrated.layout.into_value(),
    });
    if let Some(envelope) = migrated.envelope
        && let Some(m) = out.as_object_mut()
    {
        let envelope = super::writer::tree_value(envelope.json())?;
        m.insert("envelope".into(), envelope);
    }
    Ok(out)
}
