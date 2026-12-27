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
    settings.extensions = extensions
        .iter()
        .map(|name| name.parse().map_err(api_fail))
        .collect::<Result<_, _>>()?;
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
    opts: &RenderOptions,
    loss_reports: &mut Vec<Value>,
) -> Result<i32, i32> {
    let format = str_value(args, "from")
        .and_then(api::ImportFormat::from_name)
        .ok_or_else(|| usage("bad import format"))?;
    // C2-T-078: malformed BBCode bytes are refused, the other formats replace them.
    let input = if format == api::ImportFormat::Bbcode {
        let text = std::str::from_utf8(bytes).map_err(|_| {
            api_fail(api::Error::import_input(
                format,
                api::ImportInputReason::InvalidEncoding,
                "BBCode input is not valid UTF-8",
            ))
        })?;
        std::borrow::Cow::Borrowed(text)
    } else {
        String::from_utf8_lossy(bytes)
    };
    let strict = bool_value(args, "strict-losses", false);
    let mut settings = ImportOptions::default();
    settings.from = format;
    settings.raw_html = bool_value(args, "raw-html", false);
    settings.adapter = str_value(args, "adapter")
        .and_then(|s: &str| s.parse::<api::ImportAdapter>().ok())
        .unwrap_or_default();
    settings.list_table = bool_value(args, "list-table", false);
    settings.math = bool_value(args, "math", false);
    settings.max_losses = usize::MAX;
    let imported = host
        .import_document_flat(input.as_ref(), &settings)
        .map_err(api_fail)?;
    let (mut shown, losses): (Vec<Entry>, Vec<Entry>) = imported
        .diagnostics
        .into_iter()
        .filter(|e| e.channel != "import-assessment")
        .filter(|e| {
            !(e.channel == "render-loss"
                && opts.allow_losses.iter().any(|code| code.as_str() == e.code.as_str()))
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
    let migrated =
        api::migrate_tree(source, &api::MigrateOptions::default()).map_err(api_fail)?;
    lines(path, bytes, &migrated.diagnostics, true, None)?;
    let encoded = migrated.envelope.map_or_else(
        || api::encode_tree(&migrated.tree),
        |envelope| envelope.json().to_owned(),
    );
    output(&format!("{encoded}\n"))?;
    Ok(0)
}

fn render_record_options(opts: &RenderOptions) -> RenderOptions {
    let mut full_losses = opts.clone();
    // C2-T-025, C2-T-051: strict status needs parse findings, but only losses are printed.
    full_losses.parse_paths = crate::parse_paths::Mode::Skip;
    full_losses.max_losses = usize::MAX;
    full_losses.strict_losses = false;
    // Export-only codes (C2-T-027) are no render option; the export reads them from `opts`.
    full_losses
        .allow_losses
        .retain(|code| !crate::export::EXPORT_LOSS_CODES.contains(code));
    full_losses
}

#[test]
fn cli_render_skips_only_parse_paths() -> Result<(), api::Error> {
    use std::sync::Arc;

    let mut opts = RenderOptions::default();
    opts.includes = Some(api::Includes::new(Arc::new(|request| {
        Ok(api::IncludeAnswer::new(
            b"- ```\n  x\n".to_vec(),
            request.path.to_string(),
        ))
    })));
    for source in [
        "::::\n",
        "*[A]: b\n*[A]: c\nA A\n",
        "{#x}\na\n\n{#x}\nb\n",
        "{{ part.crv }}\n",
        "::: note\n[x](javascript:bad)\n",
    ] {
        let mut full = api::render_with_diagnostics(source, &opts)?;
        let cli = api::render_with_diagnostics(source, &render_record_options(&opts))?;
        assert_eq!(cli.html, full.html);
        assert_eq!(cli.suppressed_diagnostics, full.suppressed_diagnostics);
        let mut parsed = 0;
        for entry in &mut full.diagnostics {
            assert!(entry.path.is_some(), "{source} {entry:?}");
            if entry.channel == api::DiagnosticChannel::Parse {
                parsed += 1;
                entry.path = None;
            }
        }
        assert!(parsed > 0, "{source}");
        assert_eq!(cli.diagnostics, full.diagnostics, "{source}");
    }
    Ok(())
}

fn render_file(
    args: &Args,
    path: &str,
    bytes: &[u8],
    standard: &StandardExtensions,
    opts: &RenderOptions,
    reports: &mut RunReports,
) -> Result<i32, i32> {
    let host = &standard.host;
    let full_losses = render_record_options(opts);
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
    if str_value(args, "report-losses").is_some() {
        reports.losses.push(loss_report(
            path,
            &retained,
            bytes,
            suppressed,
            opts.includes.as_ref(),
        ));
    }
    if str_value(args, "report-includes").is_some() {
        reports.includes.push(include_report(path, opts, resolved_tree.unwrap()));
    }
    let strict = opts.strict_losses && lost;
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
        reports.raw_html_escaped |= rendered.raw_html_escaped;
        product(args, &format!("{}\n", rendered.html))?;
    }
    Ok(i32::from(strict_entry))
}

fn write_export_target(
    host: &Carve,
    target: &str,
    tree: Option<&api::Tree>,
    opts: &RenderOptions,
    args: &Args,
) -> Result<api::WriterResult, i32> {
    let mut writer_render = opts.clone();
    writer_render.strict_losses = false;
    let mut export = crate::export::ExportOptions::from_render(&writer_render);
    if value(args, "color").and_then(Value::as_bool) == Some(false) {
        export.use_colors = Some(false);
    }
    host.write_export_flat(target.parse().map_err(api_fail)?, tree.ok_or(2)?, &export)
        .map_err(api_fail)
}

fn render_losses(
    written: Option<&api::WriterResult>,
    rendered: &api::RenderResult,
    parsed: Option<&api::ParseResult>,
    opts: &RenderOptions,
) -> (Vec<Entry>, usize, bool) {
    let is_reportable_loss = |e: &&Entry| {
        e.channel == "render-loss" && !opts.allow_losses.iter().any(|code| code.as_str() == e.code.as_str())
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
    opts: &RenderOptions,
) -> Result<(api::RenderResult, Option<api::Tree>), i32> {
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
    opts: &RenderOptions,
    existing: Option<&api::Tree>,
) -> Result<Option<api::ParseResult>, i32> {
    let needs_tree = str_value(args, "report-includes").is_some()
        || str_value(args, "to").is_some_and(|target| target != "html");
    if needs_tree && existing.is_none() {
        Ok(Some(
            host.parse_with_diagnostics(bytes, &opts.parse_options()).map_err(api_fail)?,
        ))
    } else {
        Ok(None)
    }
}

const HELP_COLUMN: usize = 30;

fn help_line(short: Option<&str>, long: &str, text: &str) -> String {
    let left = match short {
        Some(short) => format!("  {short}, --{long}"),
        None => format!("      --{long}"),
    };
    if left.len() > HELP_COLUMN - 2 {
        format!("{left}\n{:HELP_COLUMN$}{text}\n", "")
    } else {
        format!("{left:HELP_COLUMN$}{text}\n")
    }
}

/// The value a flag takes, as ` <json>`, or nothing for a switch.
fn help_value(command: &str, row: &Value) -> String {
    let kind = row["kind"].as_str().unwrap_or("");
    if kind == "switch" {
        return String::new();
    }
    if command == "import" && row["name"] == "from" {
        return format!(" <{}>", IMPORT_FROM_VALUES.join("|"));
    }
    match row["values"].as_array() {
        Some(values) => {
            let values: Vec<&str> = values.iter().filter_map(Value::as_str).collect();
            format!(" <{}>", values.join("|"))
        }
        None => format!(" <{kind}>"),
    }
}

fn command_help(command: &str) -> String {
    #[derive(serde::Deserialize)]
    struct Commands {
        commands: Vec<Value>,
    }
    serde_json::from_str::<Commands>(include_str!("../../spec-data/cli.json"))
        .unwrap()
        .commands
        .iter()
        .find(|row| row["name"] == command)
        .and_then(|row| row["help"].as_str())
        .unwrap_or("")
        .to_string()
}

/// C2-T-007: the flags by name with the texts of `data/cli.json`, then `--help` and `--version`.
fn help(command: &str) -> String {
    let mut rows: Vec<Value> = flag_rows()
        .into_iter()
        .filter(|row| {
            let name = row["name"].as_str().unwrap_or("");
            name != command && flag_row(std::slice::from_ref(row), flags_command(command), name).is_some()
        })
        .collect();
    rows.sort_by_key(|row| {
        let name = row["name"].as_str().unwrap_or("").to_string();
        (matches!(name.as_str(), "help" | "version"), name)
    });
    let (operands, input) = if command == "merge" {
        ("[--json | --keep-layout] BASE OURS THEIRS", "All three files are required.")
    } else if rows.iter().any(|row| row["name"] == "write") {
        ("[FLAG...] [FILE...]", "Use - or omit FILE to read standard input; --write needs a file.")
    } else {
        ("[FLAG...] [FILE...]", "Use - or omit FILE to read standard input.")
    };
    let mut out = format!(
        "Usage: carve {command} {operands}\n\n{}.\n{input}\n\nFlags:\n",
        command_help(command)
    );
    for row in &rows {
        let name = row["name"].as_str().unwrap_or("");
        let text = row["help_for"][command].as_str().or(row["help"].as_str());
        out.push_str(&help_line(
            row["short"].as_str(),
            &format!("{name}{}", help_value(command, row)),
            text.unwrap_or(""),
        ));
    }
    let switch = rows
        .iter()
        .find(|row| row["kind"] == "switch")
        .and_then(|row| row["name"].as_str())
        .filter(|name| !matches!(*name, "help" | "version"));
    if let Some(name) = switch {
        let _ = writeln!(
            out,
            "\nA flag without a value, except --help and --version, also has a --no- form that turns it off,\nsuch as --no-{name}."
        );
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

/// C2-H-052: one line for the run, however many files it escaped.
fn note_raw_html(reports: &mut RunReports) {
    if std::mem::take(&mut reports.raw_html_escaped) {
        // The output is already written, so a stderr that takes no more text must not end the run.
        let _ = writeln!(
            std::io::stderr(),
            "carve: raw HTML escaped; pass --raw-html to allow it"
        );
    }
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
        println!("carve-rs {}", api::VERSION);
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
    let standard = match StandardExtensions::from_args(&args) {
        Ok(standard) => standard,
        Err(code) => return code,
    };
    let staged = match read_overwritten_inputs(&args) {
        Ok(staged) => staged,
        Err(code) => return code,
    };
    let mut reports = RunReports::default();
    let ran = run_files(&args, &standard, staged, &mut reports);
    let status = write_run_output(&args, ran, &mut reports);
    // C2-T-039: behind the line of a failure.
    note_raw_html(&mut reports);
    status
}

fn write_run_output(args: &Args, ran: Result<i32, i32>, reports: &mut RunReports) -> i32 {
    // A run without a result leaves the file as it was. The results before a failure are written, as on stdout.
    let product = args.product.take().or_else(|| (ran == Ok(0)).then(String::new));
    // In place: a renamed new file would lose links, the owner and the access list.
    if let Some((path, text)) = str_value(args, "output").zip(product)
        // C2-T-053: an input that the run has no result for stays.
        && !args.files.iter().enumerate().any(|(at, input)| {
            input != "-" && !reports.results.get(at).is_some_and(|had| *had) && same_output_file(input, path)
        })
        && let Err(e) = std::fs::write(path, text)
    {
        return fail("output-unwritable", format!("{path}: {e}"));
    }
    let status = match ran {
        Ok(status) => status,
        Err(code) => return code,
    };
    finish_run_output(args, status, reports)
}

/// The bytes of each input that is the output file too. An unreadable one ends the run before the results of the
/// files before it replace it.
fn read_overwritten_inputs(args: &Args) -> Result<Vec<Option<Vec<u8>>>, i32> {
    let mut staged = vec![None; args.files.len()];
    if let Some(path) = str_value(args, "output") {
        for (bytes, input) in staged.iter_mut().zip(&args.files) {
            if input != "-" && same_output_file(input, path) {
                *bytes = Some(read(input)?);
            }
        }
    }
    Ok(staged)
}

/// The status of all files, or that of the failure that ends the run.
fn run_files(
    args: &Args,
    standard: &StandardExtensions,
    staged: Vec<Option<Vec<u8>>>,
    reports: &mut RunReports,
) -> Result<i32, i32> {
    let mut status = 0;
    for (path, staged) in args.files.iter().zip(staged) {
        let before = args.product_parts.get();
        let code = match read_run_input(args, path, staged)? {
            Some(bytes) => match one(args, standard, path, &bytes, reports) {
                Ok(code) | Err(code @ 1) => code,
                Err(code) => return Err(code),
            },
            None => 2,
        };
        status = status.max(code);
        reports.results.push(args.product_parts.get() > before);
    }
    Ok(status)
}

fn run_merge(args: &Args) -> i32 {
    let mut sources = Vec::with_capacity(3);
    let mut trees = Vec::with_capacity(3);
    for path in &args.files {
        let bytes = match read(path) { Ok(bytes) => bytes, Err(code) => return code };
        let tree = match api::parse(bytes.as_slice(), &api::ParseOptions::default()) {
            Ok(tree) => tree,
            Err(error) => return api_fail(error),
        };
        sources.push(bytes);
        trees.push(tree);
    }
    let merged = match api::merge_tree(
        &trees[0],
        &trees[1],
        &trees[2],
        &api::TreeReadOptions::default(),
    ) {
        Ok(result) => result,
        Err(error) => return api_fail(error),
    };
    match merged {
        api::MergeResult::Merged(tree) if yes(args, "keep-layout") => run_kept_layout(&sources[1], &tree),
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
        let encoded: Value = match api::deep_json(&api::encode_tree(tree)) {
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

/// C2-T-065 `--keep-layout`: OURS with the source patch to the merged tree
/// applied, or the canonical output and one stderr line when the planner
/// returns `Unresolved` (C2-T-067 forbids a silent whole-file rewrite).
fn run_kept_layout(ours: &[u8], tree: &api::Tree) -> i32 {
    let planned = api::SourceSnapshot::parse(ours, &api::ParseOptions::default()).and_then(|snapshot| {
        api::create_source_patch(&snapshot, tree, &api::TreeReadOptions::default())
    });
    let diagnostics = match planned {
        Ok(api::SourcePatchResult::Ready { patch, .. }) => {
            return match api::apply_source_patch(ours, &patch) {
                Ok(bytes) => output_bytes(&bytes).err().unwrap_or(0),
                Err(error) => api_fail(error),
            };
        }
        Ok(api::SourcePatchResult::Unresolved { diagnostics }) => diagnostics,
        Err(error) => return api_fail(error),
    };
    let source = match Carve::default().write(tree, &WriteOptions::default()) {
        Ok(source) => source,
        Err(error) => return api_fail(error),
    };
    if let Err(code) = output(&source) { return code; }
    let detail = diagnostics.first().map_or_else(String::new, |entry| format!(": {} {}", entry.code, entry.message));
    eprintln!("carve: merge --keep-layout wrote canonical output, no source patch{detail}");
    0
}

fn output_bytes(bytes: &[u8]) -> Result<(), i32> {
    std::io::stdout()
        .write_all(bytes)
        .map_err(|e| fail("output-unwritable", e))
}

fn read_run_input(args: &Args, path: &str, staged: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, i32> {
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
