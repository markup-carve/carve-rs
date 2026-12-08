fn fmt_file(
    args: &Args,
    standard: &StandardExtensions,
    path: &str,
    bytes: &[u8],
) -> Result<i32, i32> {
    let (before, after) = formatted(args, path, bytes, standard, &standard.writer())?;
    fmt_output(args, path, bytes, &before, &after)
}
fn formatted(
    args: &Args,
    path: &str,
    bytes: &[u8],
    standard: &StandardExtensions,
    extensions: &[String],
) -> Result<(String, String), i32> {
    let host = &standard.host;
    let mut settings = FormatOptions::default();
    settings.align_tables = bool_value(args, "align-tables", false);
    settings.normalize = bool_value(args, "normalize", false);
    settings.extensions = extensions.to_vec();
    let before = if bool_value(args, "from-ast", false) {
        strict_text(path, bytes)?.to_string()
    } else {
        std::str::from_utf8(bytes).map_or_else(
            |_| String::from_utf8_lossy(bytes).into_owned(),
            str::to_string,
        )
    };
    let after = if bool_value(args, "from-ast", false) {
        let tree = standard.decode_tree(&before)?;
        let mut write = WriteOptions::default();
        write.align_tables = settings.align_tables;
        write.extensions.clone_from(&settings.extensions);
        host.write(&tree, &write).map_err(api_fail)?
    } else {
        host.format(bytes, &settings).map_err(api_fail)?
    };
    Ok((before, after))
}
fn fmt_output(
    args: &Args,
    path: &str,
    bytes: &[u8],
    before: &str,
    after: &str,
) -> Result<i32, i32> {
    let changed = bytes != after.as_bytes();
    let check = bool_value(args, "check", false);
    let diff = bool_value(args, "diff", false);
    let write = bool_value(args, "write", false);
    if !changed {
        if ![check, diff, write].contains(&true) {
            product(args, after)?;
        }
        return Ok(0);
    }
    if check {
        output(&first_change(
            path,
            &report_source_bytes(bytes, before),
            after,
        ))?;
    } else if diff {
        output(&unified(
            display(path),
            &report_source_bytes(bytes, before),
            after,
        ))?;
    } else if write {
        std::fs::write(path, after).map_err(|e| fail("output-unwritable", e))?;
    } else {
        product(args, after)?;
    }
    Ok(i32::from(check || diff))
}

/// Keep invalid source bytes visible in a check or diff report. Lossy decoding
/// alone would display the same text on both sides of a byte-only change.
fn report_source_bytes(bytes: &[u8], decoded: &str) -> String {
    if bytes == decoded.as_bytes() {
        return decoded.to_string();
    }
    let mut shown = String::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        match std::str::from_utf8(rest) {
            Ok(valid) => {
                shown.push_str(valid);
                break;
            }
            Err(error) => {
                let valid = error.valid_up_to();
                shown.push_str(std::str::from_utf8(&rest[..valid]).unwrap_or(""));
                let invalid = error.error_len().unwrap_or(rest.len() - valid);
                for byte in &rest[valid..valid + invalid] {
                    write!(shown, "\\x{byte:02X}").expect("writing to String");
                }
                rest = &rest[valid + invalid..];
            }
        }
    }
    shown
}

/// The failure category of an imported file, decided before `--max-render-losses`
/// caps the reported entries.
fn import_failure(strict: bool, losses: &[Entry]) -> Option<&'static str> {
    if strict && !losses.is_empty() {
        Some("render-loss")
    } else if losses.iter().any(|e| e.code == "writer-refused") {
        Some("writer-refused")
    } else {
        None
    }
}

/// C2-T-034: the CLI gates the file. Under `--strict-losses` any loss fails
/// it with `render-loss`; without it only a block group the writer gave up on
/// (C2-W-133) fails it with `writer-refused`, and every other loss is reported
/// beside the nearest source (C2-W-117). An allowed code is no loss (C2-T-025,
/// carve#6746) and fails neither. A failed file writes no source.
fn import_file(
    args: &Args,
    path: &str,
    bytes: &[u8],
    host: &Carve,
    opts: &Options,
    loss_reports: &mut Vec<Value>,
) -> Result<i32, i32> {
    let format = str_value(args, "from")
        .and_then(api::ImportFormat::from_name)
        .ok_or_else(|| usage("bad import format"))?;
    let input = String::from_utf8_lossy(bytes);
    let strict = bool_value(args, "strict-losses", false);
    let mut settings = ImportOptions::default();
    settings.from = format;
    settings.raw_html = bool_value(args, "raw-html", false);
    settings.adapter = str_value(args, "adapter")
        .and_then(api::ImportAdapter::from_name)
        .unwrap_or_default();
    settings.list_table = bool_value(args, "list-table", false);
    settings.math = bool_value(args, "math", false);
    let mut every = LossOptions::default();
    every.max_losses = usize::MAX;
    let imported = host
        .import_from(input.as_ref(), format, &settings, &every)
        .map_err(api_fail)?;
    let (mut shown, losses): (Vec<Entry>, Vec<Entry>) = imported
        .diagnostics
        .into_iter()
        .filter(|e| e.channel != "import-assessment")
        .filter(|e| {
            !(e.channel == "render-loss"
                && opts.allow_losses.iter().any(|code| code == e.code.as_str()))
        })
        .partition(|e| e.channel != "render-loss");
    let failure = import_failure(strict, &losses);
    let suppressed = losses.len().saturating_sub(opts.max_losses);
    let retained: Vec<Entry> = losses
        .into_iter()
        .take(opts.max_losses)
        .map(|mut e| {
            if strict {
                e.severity = "error".into();
            }
            e
        })
        .collect();
    if str_value(args, "report-losses").is_some() {
        loss_reports.push(loss_report(path, &retained, bytes, suppressed, None));
    }
    if let Some(category) = failure {
        eprintln!(
            "carve[{category}]: {}: the import lost content",
            display(path)
        );
    }
    shown.extend(retained);
    lines(path, bytes, &shown, true, None)?;
    if failure.is_some() {
        return Ok(1);
    }
    product(args, &imported.source)?;
    Ok(0)
}

fn migrate_file(path: &str, bytes: &[u8]) -> Result<i32, i32> {
    let source = strict_text(path, bytes)?;
    let migrated = api::migrate_tree(
        &Value::String(source.to_owned()),
        &api::MigrateOptions::default(),
    )
    .map_err(api_fail)?;
    lines(path, bytes, &migrated.diagnostics, true, None)?;
    let encoded = migrated
        .envelope
        .unwrap_or_else(|| api::encode_tree(&migrated.tree));
    output(&format!("{encoded}\n"))?;
    Ok(0)
}

fn render_file(
    args: &Args,
    path: &str,
    bytes: &[u8],
    standard: &StandardExtensions,
    opts: &Options,
    loss_reports: &mut Vec<Value>,
    include_reports: &mut Vec<Value>,
) -> Result<i32, i32> {
    let host = &standard.host;
    let mut full_losses = opts.clone();
    full_losses.max_losses = usize::MAX;
    full_losses.strict_losses = false;
    // Export-only codes (C2-T-027) are no render option; the export reads them from `opts`.
    full_losses
        .allow_losses
        .retain(|code| !crate::export::EXPORT_LOSS_CODES.contains(&code.as_str()));
    let (rendered, tree) = render_input(args, path, bytes, standard, &full_losses)?;
    let parsed_tree = tree_if_needed(args, bytes, host, opts, tree.as_ref())?;
    let resolved_tree = tree.as_ref().or(parsed_tree.as_ref().map(|p| &p.tree));
    let target = str_value(args, "to").filter(|s| *s != "html");
    let written = target
        .map(|target| write_export_target(host, target, resolved_tree, opts, args))
        .transpose()?;
    let (retained, suppressed, lost) =
        render_losses(written.as_ref(), &rendered, parsed_tree.as_ref(), opts);
    let strict_entry = bool_value(args, "strict", false)
        && (lost
            || rendered
                .diagnostics
                .iter()
                .chain(written.iter().flat_map(|out| &out.diagnostics))
                .any(|e| e.channel != "render-loss"));
    let strict_losses = bool_value(args, "strict-losses", false);
    if str_value(args, "report-losses").is_some() {
        loss_reports.push(loss_report(
            path,
            &retained,
            bytes,
            suppressed,
            opts.includes.as_ref(),
        ));
    }
    if str_value(args, "report-includes").is_some() {
        include_reports.push(include_report(path, resolved_tree.unwrap()));
    }
    let strict = strict_losses && lost;
    if strict {
        eprintln!(
            "carve[render-loss]: {}: {} render losses under --strict-losses",
            display(path),
            retained.len()
        );
    }
    lines(path, bytes, &retained, true, opts.includes.as_ref())?;
    if strict {
        return Ok(1);
    }
    if let Some(out) = written {
        product(args, &out.output)?;
    } else {
        product(args, &format!("{}\n", rendered.html))?;
    }
    Ok(i32::from(strict_entry))
}

fn write_export_target(
    host: &Carve,
    target: &str,
    tree: Option<&api::Tree>,
    opts: &Options,
    args: &Args,
) -> Result<api::Written, i32> {
    let mut writer_render = opts.clone();
    writer_render.strict_losses = false;
    let mut export = crate::export::ExportOptions::from_render(&writer_render);
    export.use_colors = value(args, "color").and_then(Value::as_bool) != Some(false);
    export.roundtrip = writer_render.roundtrip;
    host.write_to(target, tree.ok_or(2)?, &export)
        .map_err(api_fail)
}

fn render_losses(
    written: Option<&api::Written>,
    rendered: &api::Rendered,
    parsed: Option<&api::Parsed>,
    opts: &Options,
) -> (Vec<Entry>, usize, bool) {
    let is_reportable_loss = |e: &&Entry| {
        e.channel == "render-loss" && !opts.allow_losses.iter().any(|code| code == e.code.as_str())
    };
    let all: Vec<Entry> = if written.is_none() {
        rendered
            .diagnostics
            .iter()
            .filter(is_reportable_loss)
            .cloned()
            .collect()
    } else {
        parsed
            .into_iter()
            .flat_map(|source| &source.diagnostics)
            .chain(written.iter().flat_map(|out| &out.diagnostics))
            .filter(is_reportable_loss)
            .cloned()
            .collect()
    };
    let source_suppressed = if written.is_some() {
        parsed.map_or(0, |source| source.suppressed_diagnostics)
    } else {
        rendered.suppressed_diagnostics
    };
    let suppressed = source_suppressed + all.len().saturating_sub(opts.max_losses);
    let lost = !all.is_empty();
    let retained = all
        .into_iter()
        .take(opts.max_losses)
        .map(|mut entry| {
            if opts.strict_losses {
                entry.severity = "error".into();
            }
            entry
        })
        .collect();
    (retained, suppressed, lost)
}
fn render_input(
    args: &Args,
    path: &str,
    bytes: &[u8],
    standard: &StandardExtensions,
    opts: &Options,
) -> Result<(api::Rendered, Option<api::Tree>), i32> {
    let host = &standard.host;
    if bool_value(args, "from-ast", false) {
        let tree = standard.decode_tree(strict_text(path, bytes)?)?;
        Ok((
            host.render_tree_with_diagnostics(&tree, opts)
                .map_err(api_fail)?,
            Some(tree),
        ))
    } else {
        Ok((
            host.render_with_diagnostics(bytes, opts)
                .map_err(api_fail)?,
            None,
        ))
    }
}
fn tree_if_needed(
    args: &Args,
    bytes: &[u8],
    host: &Carve,
    opts: &Options,
    existing: Option<&api::Tree>,
) -> Result<Option<api::Parsed>, i32> {
    let needs_tree = str_value(args, "report-includes").is_some()
        || str_value(args, "to").is_some_and(|target| target != "html");
    if needs_tree && existing.is_none() {
        Ok(Some(
            host.parse_with_diagnostics(bytes, opts).map_err(api_fail)?,
        ))
    } else {
        Ok(None)
    }
}

/// The usage line and the flags `data/cli.json` gives the command.
fn help(command: &str) -> String {
    let mut out = if command == "merge" {
        "Usage: carve merge [--json] BASE OURS THEIRS\n".to_string()
    } else {
        format!("Usage: carve {command} [FLAG...] [FILE...]\n")
    };
    let command = if command == "fix" { "lint" } else { command };
    let mut flags = Vec::new();
    for row in flag_rows() {
        if flag_row(
            std::slice::from_ref(&row),
            command,
            row["name"].as_str().unwrap_or(""),
        )
        .is_none()
        {
            continue;
        }
        let kind = if command == "import" && row["name"] == "from" {
            IMPORT_FROM_VALUES.join("|")
        } else {
            match row["values"].as_array() {
                Some(values) => values
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join("|"),
                None => row["kind"].as_str().unwrap_or("").to_string(),
            }
        };
        flags.push((row["name"].as_str().unwrap_or("").to_string(), kind));
    }
    if command == "import" {
        flags.push(("directory".into(), "path".into()));
        flags.push(("math".into(), "switch".into()));
        flags.sort_by(|a, b| a.0.cmp(&b.0));
    }
    let has_llms = flags.iter().any(|(name, _)| name == "llms");
    for (name, kind) in flags {
        let _ = writeln!(out, "  --{name} {kind}");
    }
    if command == "lint" && !has_llms {
        out.push_str("  --llms switch\n");
    }
    if command == "render" {
        out.push_str("  --to html|markdown|plain|ansi\n  --quote-locale LOCALE\n  --no-color (ANSI output only)\n");
    }
    out
}

fn top_level_help() -> &'static str {
    concat!(
        "Usage: carve COMMAND [FLAG...] [FILE...]\n\n",
        "Commands:\n",
        "  render       Render Carve to HTML or another format\n",
        "  ast          Print the document tree\n",
        "  fmt          Format Carve source\n",
        "  diagnostics  Report document diagnostics\n",
        "  import       Import another format to Carve\n",
        "  migrate-ast  Migrate an older document tree\n",
        "  lint         Check Carve source\n",
        "  fix          Apply lint fixes\n",
        "  flatten      Expand includes\n",
        "  merge        Merge three Carve documents\n",
        "  region       Report a named region's lines\n",
        "  call         Call the JSON API\n\n",
        "Use carve COMMAND --help for command flags.\n",
    )
}

fn top_level_help_requested(arguments: &[String]) -> bool {
    matches!(arguments, [arg] if arg == "--help" || arg == "-h")
        || arguments.is_empty() && std::io::stdin().is_terminal()
}

pub fn run(arguments: &[String]) -> i32 {
    if top_level_help_requested(arguments) {
        print!("{}", top_level_help());
        return 0;
    }
    let args = match parse(arguments) {
        Ok(a) => a,
        Err(e) => return usage(e),
    };
    if args.version {
        println!("carve {}", api::VERSION);
        return 0;
    }
    if args.help {
        print!("{}", help(&args.command));
        return 0;
    }
    if args.command == "merge" {
        return run_merge(&args);
    }
    if let Some(source) = str_value(&args, "directory") {
        return run_directory(&args, source);
    }
    // Before `-o` truncates its file.
    let standard = match StandardExtensions::from_args(&args) {
        Ok(standard) => standard,
        Err(code) => return code,
    };
    let staged = match stage_output(&args) {
        Ok(staged) => staged,
        Err(code) => return code,
    };
    let mut status = 0;
    let mut reports = RunReports::default();
    for (path, staged_bytes) in args.files.iter().zip(staged) {
        let bytes = match read_run_input(&args, path, staged_bytes) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => {
                status = status.max(2);
                continue;
            }
            Err(code) => return code,
        };
        match one(&args, &standard, path, &bytes, &mut reports) {
            Ok(code) => status = status.max(code),
            Err(1) => status = status.max(1),
            Err(code) => return code,
        }
    }
    finish_run_output(
        &args,
        status,
        &reports.losses,
        &reports.includes,
        &reports.diagnostics,
        &reports.llms,
    )
}

fn run_merge(args: &Args) -> i32 {
    let mut trees = Vec::with_capacity(3);
    for path in &args.files {
        let bytes = match read(path) { Ok(bytes) => bytes, Err(code) => return code };
        let tree = match api::parse(bytes.as_slice(), &Options::default()) {
            Ok(tree) => tree,
            Err(error) => return api_fail(error),
        };
        trees.push(tree);
    }
    let merged = match api::merge_tree(&trees[0], &trees[1], &trees[2]) {
        Ok(result) => result,
        Err(error) => return api_fail(error),
    };
    match merged {
        api::MergeResult::Merged(tree) => run_merged_tree(&tree, yes(args, "json")),
        api::MergeResult::Conflicted(conflicts) => {
            if yes(args, "json") {
                let result = json!({"status":"conflicted", "tree":null, "conflicts":conflicts});
                if let Err(code) = output(&format!("{result}\n")) { return code; }
            }
            fail("merge-conflict", format!("{} structural conflict(s)", conflicts.len()))
        }
    }
}

fn run_merged_tree(tree: &api::Tree, json_mode: bool) -> i32 {
    if json_mode {
        let encoded: Value = match serde_json::from_str(&api::encode_tree(tree)) {
            Ok(value) => value,
            Err(error) => return fail("ast-json-invalid", error),
        };
        let result = json!({"status":"merged", "tree":encoded, "conflicts":[]});
        return output(&format!("{result}\n")).err().unwrap_or(0);
    }
    let source = match Carve::default().write(tree, &WriteOptions::default()) {
        Ok(source) => source,
        Err(error) => return api_fail(error),
    };
    output(&source).err().unwrap_or(0)
}

fn read_run_input(
    args: &Args,
    path: &str,
    staged: Option<Vec<u8>>,
) -> Result<Option<Vec<u8>>, i32> {
    match staged.map_or_else(|| read(path), Ok) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(_) if yes(args, "llms") => Ok(None),
        Err(code) => Err(code),
    }
}

#[cfg(test)]
mod import_failure_tests {
    use super::{Entry, import_failure};

    fn loss(code: &str) -> Entry {
        Entry::new(code, "warning", "render-loss", "lost")
    }

    /// C2-T-034 (carve#7524): only a block group the writer gave up on fails the file.
    #[test]
    fn only_writer_refused_fails_without_strict_losses() {
        for code in ["field-unspellable", "structure-unspellable", "import-dropped"] {
            assert_eq!(import_failure(false, &[loss(code)]), None, "{code}");
            assert_eq!(import_failure(true, &[loss(code)]), Some("render-loss"));
        }
        let refused = [loss("field-unspellable"), loss("writer-refused")];
        assert_eq!(import_failure(false, &refused), Some("writer-refused"));
        assert_eq!(import_failure(true, &refused), Some("render-loss"));
        assert_eq!(import_failure(false, &[]), None);
        assert_eq!(import_failure(true, &[]), None);
    }
}
