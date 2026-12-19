fn run_directory(args: &Args, source: &str) -> i32 {
    match crate::command_line::migrate_directory::run(
        source,
        str_value(args, "output").unwrap_or(""),
        bool_value(args, "strict-losses", false),
    ) {
        Ok(status) => i32::from(status),
        Err(error) => fail("import-input-invalid", error),
    }
}

fn finish_run_output(
    args: &Args,
    status: i32,
    losses: &[Value],
    includes: &[Value],
    diagnostics: &[Value],
    llms: &[lint_llms::Finding],
) -> i32 {
    if yes(args, "llms")
        && let Err(code) = output(&format!("{}\n", lint_llms::summary(llms)))
    {
        return code;
    }
    if bool_value(args, "json", false)
        && matches!(args.command.as_str(), "lint" | "fix" | "diagnostics")
        && let Err(code) = output(&format!("{}\n", json!({"files":diagnostics})))
    {
        return code;
    }
    if let Some(path) = str_value(args, "report-losses")
        && let Err(code) = report(path, losses)
    {
        return code;
    }
    if let Some(path) = str_value(args, "report-includes")
        && let Err(code) = report(path, includes)
    {
        return code;
    }
    status
}

pub fn region_command(args: &[String]) -> i32 {
    let mut code = false;
    let mut operands = Vec::new();
    for arg in args {
        match arg.as_str() {
            "--code" => code = true,
            "--help" | "-h" => {
                println!(
                    "Usage: carve region [--code] NAME [file]\nPrint the region's 1-based inclusive content lines as JSON."
                );
                return 0;
            }
            flag if flag.starts_with('-') && flag != "-" => {
                return usage(format!("unknown flag {flag} for region"));
            }
            _ => operands.push(arg.as_str()),
        }
    }
    if operands.is_empty() || operands.len() > 2 {
        return usage("region expects NAME [file]");
    }
    let name = operands[0];
    let file = operands.get(1).copied().unwrap_or("-");
    let bytes = match read(file) {
        Ok(bytes) => bytes,
        Err(code) => return code,
    };
    let source = String::from_utf8_lossy(&bytes);
    match crate::include::include_region(&source, name, &{
        let mut options = crate::include::RegionOptions::default();
        options.code = code;
        options
    }) {
        Ok(region) => output(&format!("{}\n", json!({"start":region.start,"end":region.end})))
            .map_or_else(|code| code, |()| 0),
        Err(reason) => fail("include-unresolved", format!("{file}: region {name} {reason}")),
    }
}

fn catalog_row<'a>(rows: &'a [Value], name: &str) -> Option<&'a Value> {
    rows.iter().find(|r| r["name"] == name)
}

fn extension_names(args: &Args, rows: &[Value]) -> Result<Vec<String>, i32> {
    let mut names = Vec::new();
    if let Some(list) = value(args, "extensions") {
        let list = list
            .as_array()
            .ok_or_else(|| usage("--extensions takes a JSON list of standard extension names"))?;
        for item in list {
            let name = item.as_str().ok_or_else(|| {
                usage("--extensions takes a JSON list of standard extension names")
            })?;
            if catalog_row(rows, name).is_none() {
                return Err(usage(format!("{name} is not a standard extension")));
            }
            if !names.iter().any(|n| n == name) {
                names.push(name.to_string());
            }
        }
    }
    Ok(names)
}

fn validate_extension_options(
    rows: &[Value],
    names: &[String],
    options: &serde_json::Map<String, Value>,
) -> Result<(), i32> {
    for (name, settings) in options {
        let Some(declared) = catalog_row(rows, name) else {
            return Err(usage(format!("{name} is not a standard extension")));
        };
        // The text leaves open options for an extension that is not enabled.
        if !names.iter().any(|n| n == name) {
            return Err(usage(format!("{name} is not among --extensions")));
        }
        let settings = settings
            .as_object()
            .ok_or_else(|| usage(format!("the options of {name} are not a JSON object")))?;
        for (option, setting) in settings {
            let row = &declared["rendererOptions"][option];
            let values = &row["values"];
            if values.is_null() {
                return Err(usage(format!("{name} has no renderer option {option}")));
            }
            // An `open` option takes any string; its values are the ones
            // with a meaning of their own (C2-X-075).
            let open = row["open"] == true && setting.is_string();
            if !open && !values.as_array().is_some_and(|v| v.contains(setting)) {
                return Err(usage(format!("bad value for the {name} option {option}")));
            }
        }
    }
    Ok(())
}

fn register_standard_extensions(
    args: &Args,
    rows: &[Value],
    names: &[String],
    options: &serde_json::Map<String, Value>,
) -> Result<Carve, i32> {
    let render = args.command == "render";
    let mut host = Carve::new();
    let mut spoiler_enabled = false;
    for name in names {
        // `carve.tab` has neither a matcher nor a transform: the matcher
        // of its parent claims it. Transform rows register (C2-X-072).
        if skip_standard_extension(rows, name) {
            continue;
        }
        let standard: api::StandardExtension = name.parse().map_err(api_fail)?;
        let setting = |key: &str| {
            options
                .get(name)
                .and_then(|o| o.get(key))
                .and_then(Value::as_str)
        };
        let mode = setting("mode");
        let enabled = match (name.as_str(), mode) {
            ("carve.spoiler" | "carve.spoilerBlock", _) if spoiler_enabled => Ok(()),
            ("carve.spoiler" | "carve.spoilerBlock", _) => {
                spoiler_enabled = true;
                let bundle = api::extensions::spoiler(api::extensions::SpoilerOptions::default());
                host.register(if render {
                    bundle
                } else {
                    bundle.without_renderers()
                })
            }
            ("carve.tabs" | "carve.cite", Some(mode)) if render => {
                host.enable_standard(standard, standard_mode(name, mode)?)
            }
            ("carve.smartQuotes", _) => {
                let mut quote_options = api::extensions::SmartQuotesOptions::default();
                quote_options.locale = setting("locale")
                    .or_else(|| str_value(args, "quote-locale"))
                    .map(str::to_string);
                host.register(api::extensions::smart_quotes(quote_options))
            }
            // An extension with no standard renderer (C2-X-058) keeps its fallback.
            _ if render => host
                .enable_standard(standard, api::StandardOptions::new().with_renderer(true))
                .or_else(|_| host.enable_standard(standard, api::StandardOptions::new())),
            _ => host.enable_standard(standard, api::StandardOptions::new()),
        };
        enabled.map_err(|e| usage(format!("{name}: {e}")))?;
    }
    Ok(host)
}

/// The standard renderer of `carve.tabs` or `carve.cite` with its host mode.
fn standard_mode(name: &str, mode: &str) -> Result<api::StandardOptions, i32> {
    let options = api::StandardOptions::new().with_renderer(true);
    if name == "carve.tabs" {
        return mode.parse::<api::extensions::TabsMode>().ok()
            .map(|mode| options.with_tabs_mode(mode))
            .ok_or_else(|| {
                usage(format!("{name}: option mode: tabs renderer mode must be css or aria"))
            });
    }
    mode.parse::<api::extensions::CitationMode>().ok()
        .map(|mode| options.with_citation_mode(mode))
        .ok_or_else(|| {
            usage(format!(
                "{name}: option mode: citations mode must be numbered or author-date"
            ))
        })
}

fn skip_standard_extension(rows: &[Value], name: &str) -> bool {
    catalog_row(rows, name).is_some_and(|r| r.get("matcher").is_none() && r["transform"] != true)
}

type FixCandidates = BTreeMap<(usize, usize), Vec<(String, String)>>;
type CollectedFixes = (FixCandidates, Vec<String>, BTreeSet<usize>, Vec<(usize, usize)>);

fn collect_fix_candidates(
    source: &str,
    options: &LintOptions,
) -> Result<CollectedFixes, i32> {
    let prepared = api::prepare_lint(source.as_bytes(), options).map_err(api_fail)?;
    let entries = prepared.lint().diagnostics;
    let fences = std::cell::OnceCell::new();
    let mut candidates = FixCandidates::new();
    let mut order = Vec::new();
    let mut headings = BTreeSet::new();
    let mut semantic = Vec::new();
    let plus = if entries.iter().any(|e| e.code == "plus-attach") {
        crate::lint::plus_fixes(source)
    } else {
        Vec::new()
    };
    for entry in entries {
        // An included file's offsets are local to that file, not to the entry source.
        let Some(range) = entry.range.filter(|_| entry.file.is_none()) else {
            continue;
        };
        if entry.code == "deprecated-semantic-name-form" {
            semantic.push((range.start_offset, range.end_offset));
            continue;
        }
        if entry.code == "fence-title-syntax" {
            let blocks = fences.get_or_init(|| fence_options_fix::Fences::collect(prepared.document().document()));
            if let Some((range, replacement)) = fence_options_fix::candidate(source, blocks, range.start_offset, range.end_offset) {
                candidates.entry(range).or_default().push((entry.code.to_string(), replacement));
                if !order.iter().any(|code| code == entry.code.as_str()) { order.push(entry.code.to_string()); }
            }
            continue;
        }
        if entry.code == "plus-attach" {
            plus_candidate(&plus, range.start_offset, &mut candidates, &mut order);
            continue;
        }
        headings.extend((entry.code == "snippet-in-heading-id").then_some(range.start_offset));
        if let Some((range, replacement)) = fragment_candidate(source, entry.code.as_str(), range.start_offset, range.end_offset) {
            if !order.iter().any(|code| code == entry.code.as_str()) { order.push(entry.code.to_string()); }
            candidates.entry(range).or_default().push((entry.code.to_string(), replacement));
        }
    }
    Ok((candidates, order, headings, semantic))
}

fn fragment_candidate(source: &str, code: &str, start: usize, end: usize) -> Option<((usize, usize), String)> {
    let slice = source.get(start..end)?;
    let replacement = fix_fragment(code, slice)?;
    if replacement == slice { return None; }
    let start = if code == "heading-closing-hashes" && start > 0 && source.as_bytes()[start - 1] == b' ' {
        start - 1
    } else { start };
    Some(((start, end), replacement))
}

/// C2-W-162: the fix range of a plus is wider than its finding.
fn plus_candidate(
    plus: &[(usize, usize, String)],
    at: usize,
    candidates: &mut FixCandidates,
    order: &mut Vec<String>,
) {
    let Some((start, end, text)) = plus.iter().find(|fix| fix.0 == at) else {
        return;
    };
    if !order.iter().any(|code| code == "plus-attach") {
        order.push("plus-attach".to_string());
    }
    candidates
        .entry((*start, *end))
        .or_default()
        .push(("plus-attach".to_string(), text.clone()));
}

fn lint_options(
    args: &Args,
    standard: &StandardExtensions,
    opts: &RenderOptions,
) -> Result<LintOptions, i32> {
    let mut lint_opts = LintOptions::default();
    lint_opts.includes.clone_from(&opts.includes);
    lint_opts.heading_ids = opts.heading_ids;
    lint_opts.extensions = standard
        .names
        .iter()
        .map(|name| name.parse().map_err(api_fail))
        .collect::<Result<_, _>>()?;
    if let Some(rules) = value(args, "rules") {
        lint_opts.rules = rule_states(rules)?;
    }
    if let Some(platforms) = value(args, "platforms") {
        lint_opts.platforms = platform_names(platforms)?;
    }
    lint_opts.upgrade = bool_value(args, "upgrade", false);
    Ok(lint_opts)
}

/// C2-T-010: a value of the wrong type is refused; `api::lint` checks the ids.
fn rule_states(v: &Value) -> Result<std::collections::HashMap<String, api::RuleSetting>, i32> {
    let Some(map) = v.as_object() else {
        return Err(usage("option rules: not a map"));
    };
    let states = map
        .iter()
        .map(|(id, state)| match state.as_str() {
            Some(state) => Ok((id, state)),
            None => Err(usage(format!("option rules: invalid rule {id}"))),
        })
        .collect::<Result<Vec<_>, i32>>()?;
    states
        .into_iter()
        .map(|(id, state)| {
            state.parse::<api::RuleSetting>().ok()
                .map(|state| (id.clone(), state))
                .ok_or_else(|| usage(format!("option rules: {id} is neither on nor off")))
        })
        .collect()
}

fn platform_names(v: &Value) -> Result<Vec<api::Platform>, i32> {
    let names = v
        .as_array()
        .and_then(|items| items.iter().map(Value::as_str).collect::<Option<Vec<_>>>())
        .ok_or_else(|| usage("option platforms: not a list of supported platform names"))?;
    names
        .into_iter()
        .map(|name| {
            name.parse::<api::Platform>().ok()
                .ok_or_else(|| usage(format!("option platforms: unknown platform {name}")))
        })
        .collect()
}

fn stage_output(args: &Args) -> Result<Vec<Option<Vec<u8>>>, i32> {
    let mut staged = vec![None; args.files.len()];
    if let Some(path) = str_value(args, "output") {
        for (index, input) in args.files.iter().enumerate() {
            if input != "-" && same_output_file(input, path) {
                staged[index] = Some(read(input)?);
            }
        }
        if let Err(e) = std::fs::write(path, "") {
            return Err(fail("output-unwritable", e));
        }
    }
    Ok(staged)
}

fn same_output_file(input: &str, output: &str) -> bool {
    if absolute(input) == absolute(output) {
        return true;
    }
    let (Ok(input_meta), Ok(output_meta)) = (std::fs::metadata(input), std::fs::metadata(output)) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        input_meta.dev() == output_meta.dev() && input_meta.ino() == output_meta.ino()
    }
    #[cfg(not(unix))]
    {
        let _ = (input_meta, output_meta);
        std::fs::canonicalize(input)
            .ok()
            .zip(std::fs::canonicalize(output).ok())
            .is_some_and(|(a, b)| a == b)
    }
}

#[cfg(test)]
mod position_tests {
    use super::Positions;

    #[test]
    fn dense_positions_on_one_line_and_many_lines() {
        for source in ["_a_ ".repeat(32_768), "_a_\n".repeat(32_768)] {
            let bytes = source.as_bytes();
            let positions = Positions::new(bytes);
            assert!(positions.marks.is_empty());
            for (number, offset) in (0..bytes.len()).step_by(4).enumerate() {
                let expected = if bytes[offset + 3] == b'\n' {
                    (number + 1, 1)
                } else {
                    (1, offset + 1)
                };
                assert_eq!(positions.place(offset), expected);
            }
        }
    }

    #[test]
    fn positions_count_code_points_and_replacement_characters() {
        let bytes = b"a\xc3\xa9\xff\n\xce\xb2";
        let positions = Positions::new(bytes);
        assert_eq!(positions.place(0), (1, 1));
        assert_eq!(positions.place(2), (1, 3));
        assert_eq!(positions.place(3), (1, 3));
        assert_eq!(positions.place(4), (1, 4));
        assert_eq!(positions.place(5), (2, 1));
        assert_eq!(positions.place(7), (2, 2));
    }

    #[test]
    fn leading_bom_takes_no_diagnostic_column() {
        let positions = Positions::new("\u{feff}# é\nq".as_bytes());
        assert_eq!(positions.place(0), (1, 1));
        assert_eq!(positions.place(3), (1, 1));
        assert_eq!(positions.place(5), (1, 3));
        assert_eq!(positions.place(8), (2, 1));
        let later = Positions::new("a\n\u{feff}b".as_bytes());
        assert_eq!(later.place(5), (2, 2));
    }

    #[test]
    fn sparse_character_marks_do_not_grow_per_byte() {
        let source = "é".repeat(65_536);
        let positions = Positions::new(source.as_bytes());
        assert!(positions.marks.len() < source.len() / 128);
        assert_eq!(positions.place(source.len()), (1, 65_537));
    }
}
