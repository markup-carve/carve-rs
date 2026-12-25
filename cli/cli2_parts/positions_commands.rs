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
        if line == 0 {
            let _ = writeln!(
                text,
                "{name}: {} {} {}{suffix}",
                e.severity, e.code, e.message
            );
        } else {
            let _ = writeln!(
                text,
                "{name}:{line}:{column}: {} {} {}{suffix}",
                e.severity, e.code, e.message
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
fn include_report(path: &str, tree: &api::Tree) -> Value {
    let dependencies: Vec<Value> = api::include_dependencies(tree)
        .into_iter()
        .map(|d| {
            let mut row = json!({"path":d.path,"read":d.file.is_some()});
            if let Some(from) = d.from.filter(|from| from != display(path)) {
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
    let old: Vec<&str> = before.trim_end_matches('\n').split('\n').collect();
    let new: Vec<&str> = after.trim_end_matches('\n').split('\n').collect();
    let mut result = format!(
        "--- a/{path}\n+++ b/{path}\n@@ -1,{} +1,{} @@\n",
        old.len(),
        new.len()
    );
    for line in old {
        let _ = writeln!(result, "-{line}");
    }
    for line in new {
        let _ = writeln!(result, "+{line}");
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
    losses: Vec<Value>,
    includes: Vec<Value>,
    diagnostics: Vec<Value>,
    llms: Vec<lint_llms::Finding>,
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
            &mut reports.losses,
            &mut reports.includes,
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
            include_reports.push(include_report(path, &tree));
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
            let mut envelope: Value = serde_json::from_str(&api::encode_envelope(&tree)).unwrap();
            envelope["document"] = serde_json::from_str(&encoded_tree).unwrap();
            envelope.to_string()
        }
    } else {
        encoded_tree
    };
    output(&format!("{encoded}\n"))?;
    if str_value(args, "report-includes").is_some() {
        include_reports.push(include_report(path, &tree));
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
        include_reports.push(include_report(path, &parsed.tree));
    }
    Ok(0)
}

fn fix_fragment(code: &str, text: &str) -> Option<String> {
    let paired = |open: &str, close: &str, left: &str, right: &str| {
        let start = text.find(open)?;
        let end = text.rfind(close)?;
        (end >= start + open.len()).then(|| {
            format!(
                "{}{}{}{}{}",
                &text[..start],
                left,
                &text[start + open.len()..end],
                right,
                &text[end + close.len()..]
            )
        })
    };
    match code {
        "markdown-strong-double-star" => paired("**", "**", "*", "*"),
        "markdown-strikethrough-double-tilde" => paired("~~", "~~", "{~", "~}"),
        "deprecated-bare-strike" => paired("~", "~", "{~", "~}"),
        "djot-subscript-tilde" => paired("~", "~", "{,", ",}"),
        "deprecated-bare-highlight" => paired("=", "=", "{=", "=}"),
        "djot-emphasis-underscore" => paired("_", "_", "/", "/"),
        "djot-intraword-underscore" => paired("_", "_", "{/", "/}"),
        // C2-T-049 permits the edit only if its replacement parses as the
        // construct it promises. Braces inside a pair need this check.
        "djot-superscript-caret" => paired("^", "^", "{^", "^}").filter(|replacement| {
            let tree = crate::tree_json(replacement, &crate::RenderOptions::default());
            serde_json::from_str::<Value>(&tree)
                .ok()
                .is_some_and(|tree| tree["children"][0]["children"][0]["type"] == "superscript")
        }),
        "heading-closing-hashes" => Some(String::new()),
        "thematic-break-spelling" => Some("***".into()),
        "djot-plus-bullet" => text
            .find('+')
            .map(|at| format!("{}-{}", &text[..at], &text[at + 1..])),
        _ => None,
    }
}

struct FixedSource {
    source: Vec<u8>,
    counts: Vec<(String, usize)>,
}

fn add_count(counts: &mut Vec<(String, usize)>, code: String, count: usize) {
    if let Some((_, total)) = counts.iter_mut().find(|(existing, _)| *existing == code) {
        *total += count;
    } else {
        counts.push((code, count));
    }
}

fn apply_fixes(bytes: &[u8], options: &LintOptions) -> Result<FixedSource, i32> {
    const MAX_PASSES: usize = 10;
    let mut source = String::from_utf8_lossy(bytes).into_owned();
    let mut seen = HashSet::new();
    let mut counts: Vec<(String, usize)> = Vec::new();
    for _ in 0..MAX_PASSES {
        if !seen.insert(source.clone()) {
            return Ok(FixedSource {
                source: source.into_bytes(),
                counts,
            });
        }
        let (candidates, order, headings, semantic) = collect_fix_candidates(&source, options)?;
        if let Some((fixed, count)) = semantic_fix::apply(&source, &semantic) {
            source = fixed;
            add_count(&mut counts, "deprecated-semantic-name-form".into(), count);
            if candidates.is_empty() && headings.is_empty() {
                return Ok(FixedSource {
                    source: source.into_bytes(),
                    counts,
                });
            }
            continue;
        }
        let mut changes: Vec<_> = candidates
            .into_iter()
            .filter_map(|(range, replacements)| {
                (replacements.iter().all(|r| r.1 == replacements[0].1))
                    .then(|| (range, replacements[0].clone()))
            })
            .collect();
        changes.sort_by_key(|(range, _)| std::cmp::Reverse(range.0));
        let mut boundary = source.len();
        let mut applied = false;
        let mut applied_counts = BTreeMap::<String, usize>::new();
        for ((start, end), (code, replacement)) in changes {
            if end > boundary {
                continue;
            }
            source.replace_range(start..end, &replacement);
            *applied_counts.entry(code).or_default() += 1;
            boundary = start;
            applied = true;
        }
        if !applied {
            // The edits of a heading hold only together, so they wait for a pass without other edits.
            let Some((fixed, count)) =
                crate::lint::fix_heading_ids(&source, Some(options), &headings)
            else {
                return Ok(FixedSource {
                    source: source.into_bytes(),
                    counts,
                });
            };
            source = fixed;
            add_count(&mut counts, "snippet-in-heading-id".into(), count);
            continue;
        }
        for code in order {
            if let Some(count) = applied_counts.remove(&code) {
                add_count(&mut counts, code, count);
            }
        }
    }
    Ok(FixedSource {
        source: source.into_bytes(),
        counts,
    })
}

fn leading_frontmatter(node: &Value) -> bool {
    node.get("type").and_then(Value::as_str) == Some("frontmatter")
        && node.pointer("/pos/startLine").and_then(Value::as_u64) == Some(1)
}

fn expand_include_nodes(value: &mut Value) {
    match value {
        Value::Array(items) => {
            let mut expanded = Vec::new();
            for mut item in std::mem::take(items) {
                if item.get("type").and_then(Value::as_str) == Some("include") {
                    if let Some(children) = item
                        .get_mut("children")
                        .and_then(Value::as_array_mut)
                        .map(std::mem::take)
                    {
                        let mut children = children;
                        // C2-T-047: the included file's leading frontmatter is not written.
                        if children.first().is_some_and(leading_frontmatter) {
                            children.remove(0);
                        }
                        let mut nested = Value::Array(children);
                        expand_include_nodes(&mut nested);
                        expanded.extend(
                            nested
                                .as_array_mut()
                                .map(std::mem::take)
                                .unwrap_or_default(),
                        );
                    }
                } else {
                    expand_include_nodes(&mut item);
                    expanded.push(item);
                }
            }
            *items = expanded;
        }
        Value::Object(map) => {
            for child in map.values_mut() {
                expand_include_nodes(child);
            }
        }
        _ => {}
    }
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
    let mut expanded: Value = serde_json::from_str(&api::encode_tree(&parsed.tree))
        .map_err(|e| fail("ast-json-invalid", e))?;
    expand_include_nodes(&mut expanded);
    let flat_tree = api::decode_tree(&expanded.to_string(), &api::TreeReadOptions::default())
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
    let FixedSource { source, counts } = if fixed {
        apply_fixes(bytes, &lint_opts)?
    } else {
        FixedSource {
            source: bytes.to_vec(),
            counts: Vec::new(),
        }
    };
    let linted = api::lint(source.as_slice(), &lint_opts).map_err(api_fail)?;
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
