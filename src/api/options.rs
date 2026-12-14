//! Option validation (C2-H-137): option values from JSON, as the JSON
//! boundary and the bindings pass them, and the lint options (C2-W-109).

use super::{DiagnosticCode, Error, FormatOptions, LintOptions, RenderOptions, WriteOptions};
use crate::options::{HeadingIds, Mode, Profile, Social, SoftBreak, UrlPolicy};
use serde_json::{Map, Value};
use std::sync::OnceLock;

/// The stages of `read_by` in `data/options.json` that each call runs.
pub(crate) fn stages(call: &str) -> Option<&'static [&'static str]> {
    Some(match call {
        "parse" | "parseWithDiagnostics" | "parseWithLayout" => &["parse", "resolve"],
        "render" | "renderWithDiagnostics" | "renderView" => &["parse", "resolve", "render"],
        "format" | "formatWithDiagnostics" | "formatSourcePatch" => &["format", "parse"],
        "write" | "writeWithDiagnostics" => &["format"],
        "lint" => &["lint", "parse"],
        "importDocument" => &["import"],
        "decodeTree" | "validateTree" | "mergeTree" | "createSourcePatch" => &["tree"],
        "includeDependencies"
        | "encodeTree"
        | "encodeEnvelope"
        | "migrateTree"
        | "diffTree"
        | "applyPatch"
        | "createReversibleTreePatch"
        | "applyReversibleTreePatch"
        | "summarizeTreeChanges"
        | "applySourcePatch"
        | "sourceFingerprint"
        | "treeFingerprint"
        | "positionOf" => &[],
        "headingId" => &["resolve"],
        _ => return None,
    })
}

fn option_rows() -> &'static [Value] {
    static ROWS: OnceLock<Vec<Value>> = OnceLock::new();
    ROWS.get_or_init(|| {
        serde_json::from_str::<Value>(include_str!("../../spec-data/options.json"))
            .ok()
            .and_then(|v| v.get("options").and_then(Value::as_array).cloned())
            .unwrap_or_default()
    })
}

fn rule_ids() -> &'static [String] {
    static IDS: OnceLock<Vec<String>> = OnceLock::new();
    IDS.get_or_init(|| {
        serde_json::from_str::<Value>(include_str!("../../spec-data/lint-rules.json"))
            .ok()
            .and_then(|v| v.get("rules").and_then(Value::as_array).cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|r| r.get("id").and_then(Value::as_str).map(str::to_string))
            .collect()
    })
}

/// C2-H-204: the codes of the render-loss channel.
fn loss_code_ids() -> &'static [String] {
    static IDS: OnceLock<Vec<String>> = OnceLock::new();
    IDS.get_or_init(|| {
        serde_json::from_str::<Value>(include_str!("../../spec-data/lint-rules.json"))
            .ok()
            .and_then(|v| v.get("rules").and_then(Value::as_array).cloned())
            .unwrap_or_default()
            .iter()
            .filter(|r| r.get("channel").and_then(Value::as_str) == Some("render-loss"))
            .filter_map(|r| r.get("id").and_then(Value::as_str).map(str::to_string))
            .collect()
    })
}

pub(super) fn loss_codes(v: &Value) -> Result<Vec<DiagnosticCode>, Error> {
    string_list("allowLosses", v)?
        .iter()
        .map(|c| {
            DiagnosticCode::from_catalog(c)
                .filter(|code| is_loss_code(*code))
                .ok_or_else(|| not_a_loss_code(c))
        })
        .collect()
}

fn is_loss_code(code: DiagnosticCode) -> bool {
    loss_code_ids().iter().any(|id| id == code.as_str())
}

fn not_a_loss_code(code: &str) -> Error {
    Error::option(
        "allowLosses",
        format!("{code} is no code of the render-loss channel"),
    )
}

/// C2-H-204: a code outside the render-loss channel is refused before the
/// render or import starts, also when a host sets the typed field.
pub(crate) fn check_loss_codes(codes: &[DiagnosticCode]) -> Result<(), Error> {
    match codes.iter().find(|c| !is_loss_code(**c)) {
        Some(c) => Err(not_a_loss_code(c.as_str())),
        None => Ok(()),
    }
}

/// The options a JSON request sets, for every stage at once.
#[derive(Debug, Clone, Default)]
#[allow(clippy::struct_excessive_bools)] // independent call options
pub(crate) struct CallOptions {
    pub options: RenderOptions,
    pub lint: LintOptions,
    pub write: WriteOptions,
    pub format: FormatOptions,
    /// `extensions` by name: the standard extensions to enable.
    pub extensions: Vec<String>,
    /// `renderers`: the extensions whose standard renderer is registered.
    pub renderers: Vec<String>,
    pub tabs_aria: bool,
    pub code_group_aria: bool,
    /// `renderers["carve.smartQuotes"].standard`: the options of its standard renderer (C2-X-075).
    pub smart_quotes: Option<super::extensions::SmartQuotesOptions>,
    /// `adapter` of the HTML importer (C2-M-102).
    pub adapter: super::ImportAdapter,
    /// `listTable` of the HTML importer (C2-M-112).
    pub list_table: bool,
    pub alignment_classes: crate::import::AlignmentClasses,
    /// `maxNodes` of the HTML importer (C2-M-114).
    pub max_nodes: Option<usize>,
    /// `maxDepth` of the HTML importer (carve-js#5846).
    pub max_depth: Option<usize>,
    /// `preserveHeadingIds` of the Markdown and GFM importers (carve#7116).
    pub preserve_heading_ids: Option<Vec<String>>,
    /// `math` of the Markdown and GFM importers (carve#7155).
    pub math: bool,
    /// The 0.1 dialect switches of the Markdown and GFM importers.
    pub dialect: super::MarkdownDialect,
}

/// Reads the options of a call from a JSON object, refusing an unknown
/// option, an option no stage of the call reads, and a refused value.
pub(crate) fn from_json(call: &str, value: Option<&Value>) -> Result<CallOptions, Error> {
    let Some(call_stages) = stages(call) else {
        return Err(Error::option("call", format!("unknown call {call}")));
    };
    from_json_in(call, call_stages, value)
}

/// The options of a `write` call to an export target, which reads the
/// render options `smartTypography`, `strictLosses` and `urlPolicy`, and the
/// Markdown export `headingShift`; plain text and ANSI refuse it (C2-H-209).
pub(crate) fn export_from_json(
    call: &str,
    target: crate::export::Target,
    value: Option<&Value>,
) -> Result<CallOptions, Error> {
    if value.and_then(|v| v.get("idPrefix")).is_some() {
        return Err(Error::unread_option(
            "idPrefix",
            format!("the {} export does not read it", target.as_str()),
        ));
    }
    if target != crate::export::Target::Markdown
        && value.and_then(|v| v.get("headingShift")).is_some()
    {
        return Err(Error::unread_option(
            "headingShift",
            format!("the {} export does not read it", target.as_str()),
        ));
    }
    from_json_in(call, &["export-markdown", "format", "render"], value)
}

fn from_json_in(
    call: &str,
    call_stages: &[&str],
    value: Option<&Value>,
) -> Result<CallOptions, Error> {
    let mut out = CallOptions::default();
    let Some(value) = value else {
        return Ok(out);
    };
    let Some(map) = value.as_object() else {
        return Err(Error::option("options", "the options are not an object"));
    };
    for (name, v) in map {
        if call == "importDocument" && matches!(name.as_str(), "maxNodes" | "maxDepth") {
            let count = Some(
                v.as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or_else(|| Error::option(name, "the value is not a count"))?,
            );
            if name == "maxNodes" {
                out.max_nodes = count;
            } else {
                out.max_depth = count;
            }
            continue;
        }
        if call == "importDocument" && import_option(&mut out, name, v)? {
            continue;
        }
        set_named_option(&mut out, call, call_stages, name, v)?;
    }
    out.lint.includes.clone_from(&out.options.includes);
    out.lint.heading_ids = out.options.heading_ids;
    let selected = out
        .extensions
        .iter()
        .map(|name| name.parse::<super::WriterExtension>())
        .collect::<Result<Vec<_>, _>>()?;
    out.lint.extensions = out
        .extensions
        .iter()
        .map(|name| name.parse::<super::LintExtension>())
        .collect::<Result<_, _>>()?;
    // The host of the call claims every enabled extension; the writer reads back tabs alone.
    let tabs = |name: &&super::WriterExtension| matches!(name.as_str(), "carve.tabs" | "carve.tab");
    out.write.extensions = selected.iter().filter(tabs).cloned().collect();
    out.format.align_tables = out.write.align_tables;
    out.format.extensions = selected;
    out.format.heading_ids = out.options.heading_ids;
    out.format.includes.clone_from(&out.options.includes);
    Ok(out)
}

fn set_named_option(
    out: &mut CallOptions,
    call: &str,
    call_stages: &[&str],
    name: &str,
    value: &Value,
) -> Result<(), Error> {
    // C2-H-096 is newer than the pinned data snapshot; the render-only
    // option is accepted here until that snapshot advances with its other cases.
    if name == "xrefDisplay" {
        if !call_stages.contains(&"render") {
            return Err(Error::unread_option(
                name,
                format!("the call {call} does not read it"),
            ));
        }
        out.options.xref_display = boolean(name, value)?;
        return Ok(());
    }
    if name == "idPrefix" {
        if !call_stages.contains(&"render") {
            return Err(Error::unread_option(
                name,
                format!("the call {call} does not read it"),
            ));
        }
        let value = value
            .as_str()
            .ok_or_else(|| Error::option(name, "not text"))?;
        valid_id_prefix(value)?;
        out.options.id_prefix = value.to_string();
        return Ok(());
    }
    let Some(row) = option_rows().iter().find(|r| r["name"] == name) else {
        return Err(Error::unknown_option(name, "unknown option"));
    };
    if !read_by(row).iter().any(|s| call_stages.contains(s)) {
        return Err(Error::unread_option(
            name,
            format!("the call {call} does not read it"),
        ));
    }
    set(out, name, value)
}

fn valid_id_prefix(value: &str) -> Result<(), Error> {
    if value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~'))
    {
        Ok(())
    } else {
        Err(Error::option(
            "idPrefix",
            "contains a character outside ASCII letters, digits, hyphens, underscores, dots and tildes",
        ))
    }
}

pub(crate) fn validate_render_options(opts: &RenderOptions) -> Result<(), Error> {
    valid_id_prefix(&opts.id_prefix)?;
    opts.labels.check()?;
    check_loss_codes(&opts.allow_losses)
}

/// The engine options of `importDocument` outside `data/options.json`.
fn import_option(out: &mut CallOptions, name: &str, v: &Value) -> Result<bool, Error> {
    match name {
        "alignmentClasses" => {
            out.alignment_classes =
                crate::import::AlignmentClasses::from_pairs(string_map(name, v)?)?;
        }
        "math" => {
            out.math = v
                .as_bool()
                .ok_or_else(|| Error::option(name, "not a boolean"))?;
        }
        "preserveHeadingIds" => out.preserve_heading_ids = Some(id_list(name, v)?),
        _ if super::MarkdownDialect::NAMES.contains(&name) => {
            let on = v
                .as_bool()
                .ok_or_else(|| Error::option(name, "not a boolean"))?;
            out.dialect.set(name, on);
        }
        _ => return Ok(false),
    }
    Ok(true)
}

fn id_list(name: &str, v: &Value) -> Result<Vec<String>, Error> {
    v.as_array()
        .and_then(|items| {
            items
                .iter()
                .map(|item| item.as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()
        })
        .ok_or_else(|| Error::option(name, "not a list of ids"))
}

fn read_by(row: &Value) -> Vec<&str> {
    match &row["read_by"] {
        Value::String(s) => vec![s.as_str()],
        Value::Array(items) => items.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

fn set(out: &mut CallOptions, name: &str, v: &Value) -> Result<(), Error> {
    if let Some(slot) = boolean_slot(out, name) {
        *slot = boolean(name, v)?;
        return Ok(());
    }
    match name {
        "rules" | "platforms" => lint_option(&mut out.lint, name, v),
        "extensions" => {
            out.extensions = standard_names(v)?;
            Ok(())
        }
        "renderers" => {
            let (names, tabs_aria, code_group_aria) = standard_renderers(v)?;
            out.renderers = names;
            out.tabs_aria = tabs_aria;
            out.code_group_aria = code_group_aria;
            out.smart_quotes = v
                .get("carve.smartQuotes")
                .and_then(|r| r.get("standard"))
                .map(smart_quotes_options)
                .transpose()?;
            Ok(())
        }
        "labels" | "symbols" | "social" | "urlPolicy" | "includes" | "codeBlockRenderer" => {
            structure(&mut out.options, name, v)
        }
        "adapter" => {
            out.adapter = enum_value(name, v, |s: &str| s.parse::<super::ImportAdapter>().ok())?;
            Ok(())
        }
        "headingShift" => {
            out.options.heading_shift = count_up_to(name, v)?;
            Ok(())
        }
        _ => enumerated(&mut out.options, name, v),
    }
}

fn enumerated(o: &mut RenderOptions, name: &str, v: &Value) -> Result<(), Error> {
    match name {
        "headingIds" => {
            o.heading_ids = enum_value(name, v, |s: &str| s.parse::<HeadingIds>().ok())?;
        }
        "mode" => o.mode = enum_value(name, v, mode)?,
        "profile" => o.profile = enum_value(name, v, |s: &str| s.parse::<Profile>().ok())?,
        "softBreak" => o.soft_break = enum_value(name, v, |s: &str| s.parse::<SoftBreak>().ok())?,
        "allowLosses" => o.allow_losses = loss_codes(v)?,
        "maxLosses" => {
            o.max_losses = v
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or_else(|| Error::option(name, "the value is not a count"))?;
        }
        _ => {
            return Err(Error::unsupported_option(
                name,
                "this engine does not read it",
            ));
        }
    }
    Ok(())
}

/// A `count` option no larger than the `maximum` of its row (C2-H-137).
fn count_up_to(name: &str, v: &Value) -> Result<u8, Error> {
    let max = option_rows()
        .iter()
        .find(|r| r["name"] == name)
        .and_then(|r| r["maximum"].as_u64())
        .unwrap_or(u64::MAX);
    v.as_u64()
        .filter(|n| *n <= max)
        .and_then(|n| u8::try_from(n).ok())
        .ok_or_else(|| Error::option(name, format!("the value is not a count from 0 to {max}")))
}

fn structure(o: &mut RenderOptions, name: &str, v: &Value) -> Result<(), Error> {
    match name {
        "labels" => labels(o, v)?,
        "symbols" => o.symbols = string_map(name, v)?.into_iter().collect(),
        "social" => o.social = Some(social(v)?),
        "urlPolicy" => o.url_policy = url_policy(v)?,
        "codeBlockRenderer" => o.code_block_renderer = code_block_renderer(v)?,
        _ => o.includes = includes(v)?,
    }
    Ok(())
}

/// `codeBlockRenderer` over the JSON boundary, where a host function cannot
/// pass: the harness function of the conformance cases, `{"syntax"?,
/// "result"}`. `result` is the HTML for a block of that syntax (any block
/// without `syntax`) with `{default}` and `{syntax}` replaced, or null for
/// the default HTML (C2-H-206, C2-H-207).
fn code_block_renderer(v: &Value) -> Result<Option<crate::options::CodeBlockRenderer>, Error> {
    const NAME: &str = "codeBlockRenderer";
    if v.is_null() {
        return Ok(None);
    }
    let Some(map) = v.as_object() else {
        return Err(Error::option(NAME, "not an object"));
    };
    if let Some(key) = map
        .keys()
        .find(|k| !matches!(k.as_str(), "syntax" | "result"))
    {
        return Err(Error::option(NAME, format!("unknown field {key}")));
    }
    let syntax = match map.get("syntax") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => return Err(Error::option(NAME, "syntax is not text")),
    };
    let result = match map.get("result") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => {
            return Err(Error::option(
                NAME,
                "returned a value that is neither text nor nothing",
            ));
        }
    };
    Ok(Some(crate::options::CodeBlockRenderer::new(
        move |request| {
            let default_html = request.default_html;
            let own_syntax = request.node.syntax.as_deref();
            if syntax.as_deref().is_some_and(|s| Some(s) != own_syntax) {
                return None;
            }
            let own = own_syntax.unwrap_or("");
            let mut rest = result.as_deref()?;
            let mut html = String::with_capacity(rest.len() + default_html.len());
            while let Some(at) = rest.find('{') {
                html.push_str(&rest[..at]);
                let tail = &rest[at..];
                let (token, value) = if tail.starts_with("{default}") {
                    ("{default}", default_html)
                } else if tail.starts_with("{syntax}") {
                    ("{syntax}", own)
                } else {
                    ("{", "{")
                };
                html.push_str(value);
                rest = &tail[token.len()..];
            }
            html.push_str(rest);
            Some(html)
        },
    )))
}

fn boolean_slot<'o>(out: &'o mut CallOptions, name: &str) -> Option<&'o mut bool> {
    let o = &mut out.options;
    Some(match name {
        "rawHtml" => &mut o.raw_html,
        "roundtrip" => &mut o.roundtrip,
        "xrefDisplay" => &mut o.xref_display,
        "sections" => &mut o.sections,
        "smartTypography" => &mut o.smart_typography,
        "sourceLines" => &mut o.source_lines,
        "strictLosses" => &mut o.strict_losses,
        "alignTables" => &mut out.write.align_tables,
        "normalize" => &mut out.format.normalize,
        "upgrade" => &mut out.lint.upgrade,
        "listTable" => &mut out.list_table,
        _ => return None,
    })
}

fn lint_option(lint: &mut LintOptions, name: &str, v: &Value) -> Result<(), Error> {
    if name == "rules" {
        lint.rules = string_map(name, v)?
            .into_iter()
            .map(|(id, setting)| {
                check_rule_id(&id)?;
                match setting.parse::<crate::lint::RuleSetting>().ok() {
                    Some(setting) => Ok((id, setting)),
                    None => Err(Error::option(
                        "rules",
                        format!("{id} is neither on nor off"),
                    )),
                }
            })
            .collect::<Result<_, Error>>()?;
    } else {
        lint.platforms = string_list(name, v)?
            .into_iter()
            .map(|p| {
                p.parse::<crate::lint::Platform>()
                    .ok()
                    .ok_or_else(|| Error::option("platforms", format!("unknown platform {p}")))
            })
            .collect::<Result<_, Error>>()?;
    }
    Ok(())
}

fn mode(s: &str) -> Option<Mode> {
    match s {
        "interactive" => Some(Mode::Interactive),
        "static" => Some(Mode::Static),
        _ => None,
    }
}

fn enum_value<T>(name: &str, v: &Value, read: fn(&str) -> Option<T>) -> Result<T, Error> {
    v.as_str()
        .and_then(read)
        .ok_or_else(|| Error::option(name, format!("{v} is not a value of the option")))
}

fn boolean(name: &str, v: &Value) -> Result<bool, Error> {
    v.as_bool()
        .ok_or_else(|| Error::option(name, "the value is not a boolean"))
}

fn object<'v>(name: &str, v: &'v Value) -> Result<&'v Map<String, Value>, Error> {
    v.as_object()
        .ok_or_else(|| Error::option(name, "the value is not an object"))
}

pub(crate) fn string_map(name: &str, v: &Value) -> Result<Vec<(String, String)>, Error> {
    object(name, v)?
        .iter()
        .map(|(k, item)| {
            item.as_str()
                .map(|s| (k.clone(), s.to_string()))
                .ok_or_else(|| Error::option(name, format!("the value of {k} is not a string")))
        })
        .collect()
}

fn string_list(name: &str, v: &Value) -> Result<Vec<String>, Error> {
    let Some(items) = v.as_array() else {
        return Err(Error::option(name, "the value is not a list"));
    };
    items
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_string)
                .ok_or_else(|| Error::option(name, "an item is not a string"))
        })
        .collect()
}

/// C2-H-125: a key left out keeps its English default; an unknown core key is
/// refused. A qualified key (`carve.spoilerBlock`) belongs to its extension.
fn labels(o: &mut RenderOptions, v: &Value) -> Result<(), Error> {
    for (k, text) in string_map("labels", v)? {
        o.labels.set(&k, text)?;
    }
    Ok(())
}

/// C2-H-126: URL templates; the host functions of the option have no JSON form.
fn social(v: &Value) -> Result<Social, Error> {
    let mut out = Social::default();
    for (k, item) in object("social", v)? {
        let at = format!("/{}", k.replace('~', "~0").replace('/', "~1"));
        let template = item
            .as_str()
            .ok_or_else(|| Error::option_at("social", &at, "not a string"))?;
        check_template(template).map_err(|message| Error::option_at("social", &at, message))?;
        match k.as_str() {
            "mentionUrl" => out.mention_url = Some(template.to_string()),
            "tagUrl" => out.tag_url = Some(template.to_string()),
            _ => {
                return Err(Error::option_at(
                    "social",
                    &at,
                    "takes host code or is unknown",
                ));
            }
        }
    }
    Ok(out)
}

/// A placeholder other than `{name}` is an option error.
fn check_template(template: &str) -> Result<(), String> {
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let after = rest.get(open + 1..).unwrap_or("");
        let Some(close) = after.find('}') else { break };
        let inner = after.get(..close).unwrap_or("");
        let placeholder = !inner.is_empty()
            && inner
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_');
        if placeholder && inner != "name" {
            return Err(format!("unknown placeholder {{{inner}}}"));
        }
        rest = after;
    }
    Ok(())
}

pub(crate) fn url_policy(v: &Value) -> Result<UrlPolicy, Error> {
    let map = object("urlPolicy", v)?;
    match (map.get("deny"), map.get("allow"), map.len()) {
        (Some(list), None, 1) => Ok(UrlPolicy::Deny(policy_list("/deny", list)?)),
        (None, Some(list), 1) => Ok(UrlPolicy::Allow(policy_list("/allow", list)?)),
        _ => Err(Error::option(
            "urlPolicy",
            "the value is an object of exactly one of deny or allow",
        )),
    }
}

/// A scheme list of `urlPolicy`, refused at its member (`/urlPolicy/deny`).
fn policy_list(at: &str, v: &Value) -> Result<Vec<String>, Error> {
    let Some(items) = v.as_array() else {
        return Err(Error::option_at("urlPolicy", at, "the value is not a list"));
    };
    items
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_string)
                .ok_or_else(|| Error::option_at("urlPolicy", at, "an item is not a string"))
        })
        .collect()
}

/// `includes` in JSON: `null`, or `{"root": DIR}` with optional `file` (the
/// id of the top-level document), `depth` and `bytes` (C2-N-003). The root
/// reads the file system.
fn includes(v: &Value) -> Result<Option<crate::include::Includes>, Error> {
    if v.is_null() {
        return Ok(None);
    }
    let map = object("includes", v)?;
    let Some(root) = map.get("root").and_then(Value::as_str) else {
        return Err(Error::option("includes", "root is missing or not a string"));
    };
    let allow_absolute = map.get("allowAbsolute").map_or(Ok(true), |v| {
        v.as_bool()
            .ok_or_else(|| Error::option("includes", "allowAbsolute is not a boolean"))
    })?;
    let resolver = root_resolver(root)?;
    let resolver = if allow_absolute {
        resolver
    } else {
        std::sync::Arc::new(move |request: &crate::include::Request<'_>| {
            if std::path::Path::new(request.path).is_absolute() {
                Err(crate::include::Cause::OutsideRoot)
            } else {
                resolver(request)
            }
        })
    };
    let mut inc = crate::include::Includes::new(resolver);
    for (k, item) in map {
        match (k.as_str(), item) {
            ("root" | "allowAbsolute", _) => {}
            ("file", Value::String(s)) => inc.file = Some(s.clone()),
            ("depth", n) => inc.depth = limit(n)?,
            ("bytes", n) => inc.bytes = limit(n)?,
            _ => {
                return Err(Error::option(
                    "includes",
                    format!("unknown or invalid field {k}"),
                ));
            }
        }
    }
    Ok(Some(inc))
}

#[cfg(feature = "fs")]
fn root_resolver(root: &str) -> Result<crate::include::Resolver, Error> {
    crate::include::fs::resolver(std::path::Path::new(root))
        .map_err(|_| Error::option("includes", "the include root cannot be read"))
}

// Without `fs` the library opens no file, so a root on the JSON boundary is refused.
#[cfg(not(feature = "fs"))]
fn root_resolver(_root: &str) -> Result<crate::include::Resolver, Error> {
    Err(Error::unsupported_option(
        "includes",
        "this build reads no files (the fs feature is off)",
    ))
}

fn limit(v: &Value) -> Result<usize, Error> {
    v.as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| Error::option("includes", "a limit is not a count"))
}

/// `extensions` in JSON: the names of standard extensions (C2-X-039). Host
/// extensions take host code (C2-T-010) and register in Rust.
fn standard_names(v: &Value) -> Result<Vec<String>, Error> {
    v.as_array()
        .and_then(|items| {
            items
                .iter()
                .map(|i| i.as_str().map(str::to_string))
                .collect::<Option<Vec<_>>>()
        })
        .ok_or_else(|| Error::option("extensions", "not a list of standard extension names"))
}

/// `renderers` in JSON: `{NAME: "standard"}`, the standard renderer of a
/// standard extension; a host renderer takes host code (C2-T-010).
fn standard_renderers(v: &Value) -> Result<(Vec<String>, bool, bool), Error> {
    let Some(map) = v.as_object() else {
        return Err(Error::option("renderers", "not an object"));
    };
    let names: Vec<String> = map
        .iter()
        .map(|(name, r)| {
            if r == "standard" || (name == "carve.smartQuotes" && r["standard"].is_object()) {
                Ok(name.clone())
            } else if matches!(name.as_str(), "carve.tabs" | "carve.codeGroup")
                && r.pointer("/standard/mode").is_some()
            {
                match r.pointer("/standard/mode").and_then(Value::as_str) {
                    Some("css" | "aria")
                        if r["standard"].as_object().is_some_and(|m| m.len() == 1) =>
                    {
                        Ok(name.clone())
                    }
                    _ => Err(Error::option(
                        "renderers",
                        format!("{name} standard mode must be css or aria"),
                    )),
                }
            } else {
                Err(Error::option(
                    "renderers",
                    format!("{name}: only \"standard\" has a JSON form"),
                ))
            }
        })
        .collect::<Result<_, _>>()?;
    Ok((
        names,
        v.pointer("/carve.tabs/standard/mode") == Some(&Value::String("aria".into())),
        v.pointer("/carve.codeGroup/standard/mode") == Some(&Value::String("aria".into())),
    ))
}

/// The `standard` object of a `carve.smartQuotes` renderer: `locale` and the four quote glyphs.
fn smart_quotes_options(v: &Value) -> Result<super::extensions::SmartQuotesOptions, Error> {
    let mut out = super::extensions::SmartQuotesOptions::default();
    for (key, value) in v.as_object().into_iter().flatten() {
        let slot = match key.as_str() {
            "locale" => &mut out.locale,
            "openDoubleQuote" => &mut out.open_double_quote,
            "closeDoubleQuote" => &mut out.close_double_quote,
            "openSingleQuote" => &mut out.open_single_quote,
            "closeSingleQuote" => &mut out.close_single_quote,
            _ => {
                return Err(Error::option(
                    "renderers",
                    format!("carve.smartQuotes: unknown standard option {key}"),
                ));
            }
        };
        let Some(text) = value.as_str() else {
            return Err(Error::option(
                "renderers",
                format!("carve.smartQuotes: {key} is not a string"),
            ));
        };
        *slot = Some(text.to_string());
    }
    Ok(out)
}

/// C2-W-109: every rule id is one of `data/lint-rules.json`; the setting
/// and platform types admit only the values of `data/options.json`.
pub(crate) fn check_lint(opts: &LintOptions) -> Result<(), Error> {
    opts.rules.keys().try_for_each(|id| check_rule_id(id))
}

/// C2-W-109: a rule id of `data/lint-rules.json`.
fn check_rule_id(id: &str) -> Result<(), Error> {
    if rule_ids().iter().any(|known| known == id) {
        Ok(())
    } else {
        Err(Error::option("rules", format!("unknown rule {id}")))
    }
}
