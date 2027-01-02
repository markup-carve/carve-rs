/// C2-N-087: the text of each included file an entry names, to count its line and column in.
fn included_sources(
    entries: &[Entry],
    includes: Option<&crate::include::Includes>,
) -> BTreeMap<String, Vec<u8>> {
    let mut sources = BTreeMap::new();
    let Some(includes) = includes else {
        return sources;
    };
    let options = json!({});
    let sites = entries
        .iter()
        .flat_map(|e| e.included_by.iter().filter_map(|site| site.file.as_deref()));
    for name in entries
        .iter()
        .filter_map(|e| e.file.as_deref())
        .chain(sites)
    {
        if sources.contains_key(name) || includes.file.as_deref() == Some(name) {
            continue;
        }
        let request = crate::include::Request::new(name, None, &options, None);
        if let Ok(answer) = (includes.resolver)(&request) {
            sources.insert(name.to_string(), answer.text);
        }
    }
    sources
}
struct Places<'b> {
    own: Positions<'b>,
    files: BTreeMap<&'b str, Positions<'b>>,
}
impl<'b> Places<'b> {
    fn new(bytes: &'b [u8], sources: &'b BTreeMap<String, Vec<u8>>) -> Self {
        Self {
            own: Positions::new(bytes),
            files: sources
                .iter()
                .map(|(name, text)| (name.as_str(), Positions::new(text)))
                .collect(),
        }
    }
    fn place(&self, entry: &Entry, offset: usize) -> (usize, usize) {
        self.place_in(entry.file.as_deref(), offset)
    }
    fn place_in(&self, file: Option<&str>, offset: usize) -> (usize, usize) {
        file.and_then(|name| self.files.get(name))
            .unwrap_or(&self.own)
            .place(offset)
    }
}
fn located(
    entries: &[Entry],
    bytes: &[u8],
    includes: Option<&crate::include::Includes>,
) -> Vec<Value> {
    if entries.is_empty() {
        return Vec::new();
    }
    let sources = included_sources(entries, includes);
    let positions = Places::new(bytes, &sources);
    entries
        .iter()
        .map(|entry| {
            let mut v = serde_json::to_value(entry).unwrap();
            if let Some(range) = entry.range {
                let (line, column) = positions.place(entry, range.start_offset);
                v["line"] = json!(line);
                v["column"] = json!(column);
            }
            // C2-T-020: each include site gets its line and column too.
            for (index, site) in entry.included_by.iter().enumerate() {
                let (line, column) =
                    positions.place_in(site.file.as_deref(), site.range.start_offset);
                v["includedBy"][index]["line"] = json!(line);
                v["includedBy"][index]["column"] = json!(column);
            }
            v
        })
        .collect()
}
/// C2-T-019: ` (included from FILE:LINE:COLUMN > ...)`, the include sites from the top-level document inward.
fn included_from(entry: &Entry, positions: &Places<'_>, input: &str) -> String {
    let mut sites = String::new();
    for site in &entry.included_by {
        let (line, column) = positions.place_in(site.file.as_deref(), site.range.start_offset);
        let name = site.file.as_deref().unwrap_or(input);
        let sep = if sites.is_empty() { "" } else { " > " };
        let _ = write!(sites, "{sep}{name}:{line}:{column}");
    }
    if sites.is_empty() {
        sites
    } else {
        format!(" (included from {sites})")
    }
}
/// A message can quote the input, whose control characters a terminal would act on.
fn printable(message: &str) -> std::borrow::Cow<'_, str> {
    if !message.contains(char::is_control) {
        return message.into();
    }
    let mut out = String::with_capacity(message.len());
    for c in message.chars() {
        if c.is_control() && c != '\t' && c != '\n' {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out.into()
}

fn lines(
    path: &str,
    bytes: &[u8],
    entries: &[Entry],
    stderr: bool,
    includes: Option<&crate::include::Includes>,
) -> Result<(), i32> {
    if entries.is_empty() {
        return Ok(());
    }
    let mut text = String::new();
    let sources = included_sources(entries, includes);
    let positions = Places::new(bytes, &sources);
    for e in entries {
        let (line, column) = e
            .range
            .map_or((0, 0), |r| positions.place(e, r.start_offset));
        let name = e.file.as_deref().unwrap_or(display(path));
        let suffix = included_from(e, &positions, display(path));
        let message = printable(&e.message);
        if line == 0 {
            let _ = writeln!(
                text,
                "{name}: {} {} {}{suffix}",
                e.severity, e.code, message
            );
        } else {
            let _ = writeln!(
                text,
                "{name}:{line}:{column}: {} {} {}{suffix}",
                e.severity, e.code, message
            );
        }
    }
    if stderr {
        std::io::stderr()
            .write_all(text.as_bytes())
            .map_err(|e| fail("output-unwritable", e))
    } else {
        output(&text)
    }
}
fn loss_report(
    path: &str,
    entries: &[Entry],
    bytes: &[u8],
    suppressed: usize,
    includes: Option<&crate::include::Includes>,
) -> Value {
    json!({"file":display(path),"diagnostics":located(entries,bytes,includes),"suppressed":suppressed})
}
/// A dependency of the entry itself names no including file.
fn include_report(path: &str, opts: &RenderOptions, tree: &api::Tree) -> Value {
    let entry = opts.includes.as_ref().and_then(|i| i.file.as_deref());
    let dependencies: Vec<Value> = api::include_dependencies(tree)
        .into_iter()
        .map(|d| {
            let mut row = json!({"path":d.path,"read":d.file.is_some()});
            if let Some(from) = d.from.filter(|from| Some(from.as_str()) != entry) {
                row["from"] = json!(from);
            }
            if let Some(file) = d.file {
                row["file"] = json!(file);
            }
            row
        })
        .collect();
    json!({"file":display(path),"dependencies":dependencies})
}
fn first_change(path: &str, before: &str, after: &str) -> String {
    let old: Vec<&str> = before.split_inclusive('\n').collect();
    let new: Vec<&str> = after.split_inclusive('\n').collect();
    let at = (0..old.len().max(new.len()))
        .find(|&i| old.get(i) != new.get(i))
        .unwrap_or(0);
    let side = |prefix: &str, line: Option<&&str>| match line {
        Some(s) => format!("{prefix} {}", s.trim_end_matches(['\r', '\n'])),
        None => prefix.into(),
    };
    format!(
        "{}:{}\n{}\n{}\n",
        display(path),
        at + 1,
        side("-", old.get(at)),
        side("+", new.get(at))
    )
}
fn unified(path: &str, before: &str, after: &str) -> String {
    let old: Vec<&str> = before.split_inclusive('\n').collect();
    let new: Vec<&str> = after.split_inclusive('\n').collect();
    // An empty side starts at line 0.
    let range = |lines: &[&str]| format!("{},{}", lines.len().min(1), lines.len());
    let mut result = format!(
        "--- a/{path}\n+++ b/{path}\n@@ -{} +{} @@\n",
        range(&old),
        range(&new)
    );
    for (sign, lines) in [('-', old), ('+', new)] {
        for line in lines {
            result.push(sign);
            result.push_str(line);
            if !line.ends_with('\n') {
                result.push_str("\n\\ No newline at end of file\n");
            }
        }
    }
    result
}
/// C2-T-010: the standard extensions `--extensions` names, with the renderer
/// options `--extension-options` gives them, checked against
/// `data/extensions.json`; every refusal is a usage error.
struct StandardExtensions {
    names: Vec<String>,
    host: Carve,
}

#[derive(serde::Deserialize)]
struct RequiredExtensions {
    #[serde(default)]
    extensions: Vec<RequiredName>,
    document: Option<Box<Self>>,
}

#[derive(serde::Deserialize)]
struct RequiredName {
    name: String,
    required: bool,
}

impl StandardExtensions {
    fn accepts(&self, name: &str) -> bool {
        self.host.has_extension(name) || self.names.iter().any(|registered| registered == name)
    }

    fn decode_tree(&self, input: &str) -> Result<api::Tree, i32> {
        let extensions = self.host.declarations();
        let read = api::TreeReadOptions {
            extensions: &extensions,
            ..api::TreeReadOptions::default()
        };
        let tree = api::decode_tree(input, &read).map_err(api_fail)?;
        let header: RequiredExtensions =
            serde_json::from_str(input).map_err(|e| fail("ast-json-invalid", e))?;
        let mut headers = vec![(&header, "")];
        if let Some(document) = header.document.as_deref() {
            headers.push((document, "/document"));
        }
        for (header, prefix) in headers {
            for (index, declaration) in header.extensions.iter().enumerate() {
                if declaration.required && !self.accepts(&declaration.name) {
                    return Err(fail(
                        "ast-json-invalid",
                        format!("{prefix}/extensions/{index}: an unknown required extension"),
                    ));
                }
            }
        }
        Ok(tree)
    }

    fn from_args(args: &Args) -> Result<Self, i32> {
        let mut standard = Self::from_catalog(args)?;
        // A listed `carve.smartQuotes` already took the locale.
        let listed = standard.names.iter().any(|n| n == "carve.smartQuotes");
        if let Some(locale) = str_value(args, "quote-locale").filter(|_| !listed) {
            let mut quote_options = api::extensions::SmartQuotesOptions::default();
            quote_options.locale = Some(locale.to_string());
            let quotes = api::extensions::smart_quotes(quote_options);
            standard
                .host
                .register(quotes)
                .map_err(|e| usage(format!("--quote-locale: {e}")))?;
        }
        Ok(standard)
    }
    fn from_catalog(args: &Args) -> Result<Self, i32> {
        if value(args, "extensions").is_none() && value(args, "extension-options").is_none() {
            return Ok(Self {
                names: Vec::new(),
                host: Carve::new(),
            });
        }
        let rows: Value = serde_json::from_str(include_str!("../../spec-data/extensions.json"))
            .unwrap_or(Value::Null);
        let rows = rows["extensions"].as_array().cloned().unwrap_or_default();
        let names = extension_names(args, &rows)?;
        let empty = serde_json::Map::new();
        let options = match value(args, "extension-options") {
            Some(v) => v
                .as_object()
                .ok_or_else(|| usage("--extension-options takes a JSON object"))?,
            None => &empty,
        };
        validate_extension_options(&rows, &names, options)?;
        let host = register_standard_extensions(args, &rows, &names, options)?;
        Ok(Self { names, host })
    }
    /// The names the Carve writer models claims for (`writer.md`).
    fn writer(&self) -> Vec<String> {
        self.names
            .iter()
            .filter(|n| matches!(n.as_str(), "carve.tabs" | "carve.tab"))
            .cloned()
            .collect()
    }
}
#[derive(Default)]
struct RunReports {
    /// For each file read, whether it added to the product.
    results: Vec<bool>,
    losses: Vec<Value>,
    includes: Vec<Value>,
    diagnostics: Vec<Value>,
    llms: Vec<lint_llms::Finding>,
    /// C2-H-052: whether an HTML result of the run holds escaped raw HTML.
    escaped_raw_html: bool,
}

fn one(
    args: &Args,
    standard: &StandardExtensions,
    path: &str,
    bytes: &[u8],
    reports: &mut RunReports,
) -> Result<i32, i32> {
    let host = &standard.host;
    let opts = options(args, path)?;
    match args.command.as_str() {
        "ast" => ast_file(args, path, bytes, host, &opts, &mut reports.includes),
        "diagnostics" => diagnostics_file(
            args,
            path,
            bytes,
            host,
            &opts,
            &mut reports.includes,
            &mut reports.diagnostics,
        ),
        "lint" | "fix" => lint_file(args, standard, path, bytes, &opts, reports),
        "flatten" => flatten_file(args, path, bytes, host, &opts),
        "fmt" => fmt_file(args, standard, path, bytes),
        "import" => import_file(args, path, bytes, host, &opts, &mut reports.losses),
        "migrate-ast" => migrate_file(path, bytes),
        _ => render_file(
            args,
            path,
            bytes,
            standard,
            &opts,
            reports,
        ),
    }
}

/// The JSON line of the render view, which is also written and dropped once per level.
fn render_view_text(
    host: &Carve,
    bytes: &[u8],
    opts: &RenderOptions,
    positions: bool,
) -> Result<String, api::Error> {
    crate::api::deep_view::on_deep_stack(|| {
        let mut view = serde_json::to_value(host.render_view(bytes, opts)?)
            .map_err(|error| api::Error::option("renderView", error.to_string()))?;
        if !positions {
            omit_view_positions(&mut view);
        }
        Ok(format!("{view}\n"))
    })
}

fn ast_file(
    args: &Args,
    path: &str,
    bytes: &[u8],
    host: &Carve,
    opts: &RenderOptions,
    include_reports: &mut Vec<Value>,
) -> Result<i32, i32> {
    if str_value(args, "view") == Some("render") {
        let positions = bool_value(args, "positions", true);
        output(&render_view_text(host, bytes, opts, positions).map_err(api_fail)?)?;
        if str_value(args, "report-includes").is_some() {
            let tree = host.parse(bytes, &opts.parse_options()).map_err(api_fail)?;
            include_reports.push(include_report(path, opts, &tree));
        }
        return Ok(0);
    }
    let tree = host.parse(bytes, &opts.parse_options()).map_err(api_fail)?;
    let positions = bool_value(args, "positions", true);
    let mut encode_options = api::EncodeOptions::default();
    encode_options.positions = positions;
    let encoded_tree = api::encode_tree_with(&tree, encode_options);
    let encoded = if bool_value(args, "envelope", false) {
        if positions {
            api::encode_envelope(&tree)
        } else {
            let json_error = |e| fail("ast-json-invalid", e);
            let mut envelope: Value =
                api::deep_json(&api::encode_envelope(&tree)).map_err(json_error)?;
            envelope["document"] = api::deep_json(&encoded_tree).map_err(json_error)?;
            envelope.to_string()
        }
    } else {
        encoded_tree
    };
    output(&format!("{encoded}\n"))?;
    if str_value(args, "report-includes").is_some() {
        include_reports.push(include_report(path, opts, &tree));
    }
    Ok(0)
}

fn omit_view_positions(value: &mut Value) {
    let mut pending = vec![value];
    while let Some(node) = pending.pop() {
        match node {
            Value::Object(map) => {
                if map.contains_key("type") {
                    map.remove("pos");
                    map.remove("segments");
                }
                pending.extend(map.values_mut());
            }
            Value::Array(items) => pending.extend(items.iter_mut()),
            _ => {}
        }
    }
}

fn diagnostics_file(
    args: &Args,
    path: &str,
    bytes: &[u8],
    host: &Carve,
    opts: &RenderOptions,
    include_reports: &mut Vec<Value>,
    diagnostics: &mut Vec<Value>,
) -> Result<i32, i32> {
    let parsed = host.parse_with_diagnostics(bytes, &opts.parse_options()).map_err(api_fail)?;
    if bool_value(args, "json", false) {
        diagnostics.push(loss_report(
            path,
            &parsed.diagnostics,
            bytes,
            parsed.suppressed_diagnostics,
            opts.includes.as_ref(),
        ));
    } else {
        lines(
            path,
            bytes,
            &parsed.diagnostics,
            false,
            opts.includes.as_ref(),
        )?;
    }
    if str_value(args, "report-includes").is_some() {
        include_reports.push(include_report(path, opts, &parsed.tree));
    }
    Ok(0)
}

fn leading_frontmatter(node: &Value) -> bool {
    node.get("type").and_then(Value::as_str) == Some("frontmatter")
        && node.pointer("/pos/startLine").and_then(Value::as_u64) == Some(1)
}

/// Puts the children of each include in its place. The values still to visit wait in a `Vec`: a chain of includes nests
/// past the depth of one file, and the host sizes the stack on WASM.
fn expand_include_nodes(root: &mut Value) {
    let mut pending = vec![root];
    while let Some(value) = pending.pop() {
        match value {
            Value::Array(items) => {
                *items = without_includes(std::mem::take(items));
                pending.extend(items.iter_mut());
            }
            Value::Object(map) => pending.extend(map.values_mut()),
            _ => {}
        }
    }
}

/// `items` with the children of each include in its place, through every include among those children.
fn without_includes(items: Vec<Value>) -> Vec<Value> {
    let mut expanded = Vec::with_capacity(items.len());
    let mut open = vec![items.into_iter()];
    while let Some(list) = open.last_mut() {
        let Some(mut item) = list.next() else {
            open.pop();
            continue;
        };
        if item.get("type").and_then(Value::as_str) != Some("include") {
            expanded.push(item);
        } else if let Some(Value::Array(mut children)) = item.get_mut("children").map(Value::take) {
            // C2-T-047: the included file's leading frontmatter is not written.
            if children.first().is_some_and(leading_frontmatter) {
                children.remove(0);
            }
            open.push(children.into_iter());
        }
    }
    expanded
}

fn flatten_file(
    args: &Args,
    path: &str,
    bytes: &[u8],
    host: &Carve,
    opts: &RenderOptions,
) -> Result<i32, i32> {
    let parsed = host.parse_with_diagnostics(bytes, &opts.parse_options()).map_err(api_fail)?;
    let causes: Vec<_> = parsed
        .diagnostics
        .iter()
        .filter(|e| e.code.as_str().starts_with("include-"))
        .cloned()
        .collect();
    if !causes.is_empty() {
        eprintln!("carve[include-unresolved]: {path}: an include did not expand");
        lines(path, bytes, &causes, true, opts.includes.as_ref())?;
        return Ok(1);
    }
    let mut expanded: Value = api::deep_json(&api::encode_tree(&parsed.tree))
        .map_err(|e| fail("ast-json-invalid", e))?;
    expand_include_nodes(&mut expanded);
    flatten_definitions::move_to_top_level(&mut expanded);
    flatten_definitions::fill_empty_bodies(&mut expanded);
    let flat_json = api::value_json(&expanded);
    api::json_payload::drop_value_iteratively(expanded);
    let flat_tree = api::decode_tree(&flat_json, &api::TreeReadOptions::default())
        .map_err(api_fail)?;
    let flattened = host
        .write(&flat_tree, &WriteOptions::default())
        .map_err(api_fail)?;
    let expanded_html = host
        .render_tree(&parsed.tree, &RenderOptions::default())
        .map_err(api_fail)?;
    let flat_html = host
        .render(flattened.as_str(), &RenderOptions::default())
        .map_err(api_fail)?;
    if expanded_html != flat_html {
        eprintln!("carve[flatten-changed]: {path}: flattened HTML differs");
        return Ok(1);
    }
    product(args, &flattened)?;
    Ok(0)
}

fn lint_file(
    args: &Args,
    standard: &StandardExtensions,
    path: &str,
    bytes: &[u8],
    opts: &RenderOptions,
    reports: &mut RunReports,
) -> Result<i32, i32> {
    let lint_opts = lint_options(args, standard, opts)?;
    // C2-T-049: under `--fix` every rule keeps the state it has under `lint`.
    let fixed = args.command == "fix" || bool_value(args, "fix", false);
    let (source, counts, linted) = if fixed {
        let fixed = fix_pass::fix(bytes, &lint_opts)?;
        (fixed.source.into_bytes(), fixed.counts, fixed.record)
    } else {
        let linted = api::lint(bytes, &lint_opts).map_err(api_fail)?;
        (bytes.to_vec(), Vec::new(), linted)
    };
    let suppressed = linted.suppressed_diagnostics;
    let entries: Vec<Entry> = linted
        .diagnostics
        .into_iter()
        .filter(|e| !ignored_lint_entry(args, path, e))
        .collect();
    if fixed {
        if bool_value(args, "write", false) {
            if source != bytes {
                std::fs::write(path, &source).map_err(|e| fail("output-unwritable", e))?;
            }
        } else {
            output(&String::from_utf8_lossy(&source))?;
        }
    }
    if !counts.is_empty() {
        let summary = counts
            .iter()
            .map(|(code, count)| format!("{code} {count}"))
            .collect::<Vec<_>>()
            .join(", ");
        eprintln!("{}: fixed {summary}", display(path));
    }
    emit_lint_results(args, path, &source, &entries, suppressed, opts, reports)?;
    Ok(lint_exit_status(args, &entries))
}

fn emit_lint_results(
    args: &Args,
    path: &str,
    source: &[u8],
    entries: &[Entry],
    suppressed: usize,
    opts: &RenderOptions,
    reports: &mut RunReports,
) -> Result<(), i32> {
    if bool_value(args, "llms", false) {
        let sources = included_sources(entries, opts.includes.as_ref());
        let positions = Places::new(source, &sources);
        for entry in entries {
            let (line, column) = entry
                .range
                .map_or((0, 0), |range| positions.place(entry, range.start_offset));
            let file = entry
                .file
                .clone()
                .or_else(|| (args.files.len() > 1).then(|| display(path).to_string()));
            reports.llms.push(lint_llms::Finding {
                code: entry.code.to_string(),
                line,
                column,
                file,
            });
        }
    } else if bool_value(args, "json", false) {
        reports.diagnostics.push(loss_report(
            path,
            entries,
            source,
            suppressed,
            opts.includes.as_ref(),
        ));
    } else {
        let fixed = args.command == "fix" || bool_value(args, "fix", false);
        lines(
            path,
            source,
            entries,
            fixed && !bool_value(args, "write", false),
            opts.includes.as_ref(),
        )?;
    }
    Ok(())
}

fn lint_exit_status(args: &Args, entries: &[Entry]) -> i32 {
    i32::from(entries.iter().any(|e| {
        bool_value(args, "strict", false) || e.severity == "warning" || e.severity == "error"
    }))
}

fn ignored_lint_entry(args: &Args, path: &str, entry: &Entry) -> bool {
    value(args, "ignore")
        .and_then(Value::as_array)
        .is_some_and(|files| {
            files
                .iter()
                .any(|f| f.as_str() == Some(path) || f.as_str() == entry.file.as_deref())
        })
}

#[cfg(test)]
mod expand_include_nodes_tests {
    use super::{expand_include_nodes, json};
    use crate::api::json_payload::drop_value_iteratively;

    #[test]
    fn includes_give_way_to_their_children_at_every_place() {
        let text = |value: &str| json!({ "type": "text", "value": value });
        let front = json!({ "type": "frontmatter", "pos": { "startLine": 1 } });
        let later = json!({ "type": "frontmatter", "pos": { "startLine": 3 } });
        let inner = json!({ "type": "include", "children": [front, text("b"), later] });
        let mut tree = json!({
            "children": [text("a"), { "type": "include", "children": [front, inner, text("c")] }, { "type": "include" }],
            "slots": { "body": [{ "type": "div", "children": [inner] }] },
        });
        expand_include_nodes(&mut tree);
        let expected = json!({
            "children": [text("a"), text("b"), later, text("c")],
            "slots": { "body": [{ "type": "div", "children": [text("b"), later] }] },
        });
        assert_eq!(tree, expected);
    }

    #[test]
    fn a_deep_tree_takes_no_stack_per_level() {
        let run = || {
            let mut tree = json!({ "type": "text" });
            for level in 0..32_000 {
                let kind = if level % 2 == 0 { "include" } else { "div" };
                let mut node = json!({ "type": kind });
                node["children"] = super::Value::Array(vec![tree]);
                tree = node;
            }
            expand_include_nodes(&mut tree);
            drop_value_iteratively(tree);
        };
        let thread = std::thread::Builder::new().stack_size(1 << 18).spawn(run);
        assert!(thread.is_ok_and(|thread| thread.join().is_ok()));
    }
}
