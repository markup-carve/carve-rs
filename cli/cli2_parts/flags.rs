const IMPORT_FROM_VALUES: &[&str] = &["html", "markdown", "gfm", "djot", "bbcode"];

#[derive(Default)]
struct Args {
    command: String,
    files: Vec<String>,
    values: BTreeMap<String, Value>,
    help: bool,
    version: bool,
    /// The result for `--output`, held until the run is over. `None` until a file gives one.
    product: std::cell::RefCell<Option<String>>,
    /// How many results `product` took, empty ones included.
    product_parts: std::cell::Cell<usize>,
}

fn fail(category: &str, message: impl std::fmt::Display) -> i32 {
    eprintln!("carve[{category}]: {message}");
    if matches!(
        category,
        "render-loss"
            | "writer-refused"
            | "import-tree-invalid"
            | "merge-conflict"
            | "include-unresolved"
            | "flatten-changed"
    ) {
        1
    } else {
        2
    }
}
fn api_fail(error: api::Error) -> i32 {
    fail(error.category().as_str(), error)
}
fn usage(message: impl std::fmt::Display) -> i32 {
    fail("usage", message)
}
/// C2-T-081
fn print_version() -> i32 {
    println!("carve-rs {}", api::VERSION);
    0
}
/// The flag rows of `data/cli.json` this engine accepts: every `flags` row
/// and the `engine_flags` rows that name `carve-rs` (C2-T-003).
fn flag_rows() -> Vec<Value> {
    #[derive(serde::Deserialize)]
    struct Rows {
        flags: Vec<Value>,
        engine_flags: Vec<Value>,
    }
    let rows = serde_json::from_str::<Rows>(include_str!("../../spec-data/cli.json")).unwrap();
    let mut flags = rows.flags;
    flags.extend(rows.engine_flags.into_iter().filter(|row| {
        row["engines"]
            .as_array()
            .is_some_and(|engines| engines.iter().any(|engine| engine == "carve-rs"))
    }));
    flags
}
/// The command whose flag rows `command` takes (`flags_of`, as `fix` takes
/// those of `lint`).
fn flags_command(command: &str) -> &str {
    if command == "fix" { "lint" } else { command }
}
fn flag_row<'a>(rows: &'a [Value], command: &str, name: &str) -> Option<&'a Value> {
    rows.iter().find(|r| {
        r["name"] == name
            && r["commands"]
                .as_array()
                .is_some_and(|c| c.iter().any(|c| c == command))
    })
}
fn parse(arguments: &[String]) -> Result<Args, String> {
    let commands = [
        "render",
        "ast",
        "fmt",
        "diagnostics",
        "import",
        "migrate-ast",
        "lint",
        "fix",
        "flatten",
        "merge",
    ];
    let command = arguments
        .first()
        .filter(|a| commands.contains(&a.as_str()))
        .map_or("render", String::as_str);
    let mut parsed = Args {
        command: command.into(),
        ..Default::default()
    };
    let mut rows: Option<Vec<Value>> = None;
    let mut at = usize::from(arguments.first().is_some_and(|a| a == command));
    while at < arguments.len() {
        match arguments[at].as_str() {
            "--" => {
                parsed.files.extend(arguments[at + 1..].iter().cloned());
                break;
            }
            "--help" | "-h" => parsed.help = true,
            "--version" | "-V" => parsed.version = true,
            arg if arg == "-" || !arg.starts_with('-') => parsed.files.push(arg.into()),
            _ => {
                let rows = rows.get_or_insert_with(flag_rows);
                at = read_flag(arguments, at, rows, &mut parsed)?;
            }
        }
        at += 1;
    }
    if parsed.files.is_empty() {
        parsed.files.push("-".into());
    }
    if !parsed.help && !parsed.version {
        validate_args(&parsed)?;
    }
    Ok(parsed)
}

fn read_flag(
    arguments: &[String],
    at: usize,
    rows: &[Value],
    parsed: &mut Args,
) -> Result<usize, String> {
    let arg = &arguments[at];
    let (spelling, glued) = arg
        .split_once('=')
        .map_or((arg.as_str(), None), |(a, b)| (a, Some(b)));
    let name = match spelling.strip_prefix("--") {
        Some(name) => name,
        None => short_flag(rows, &parsed.command, spelling)
            .ok_or_else(|| format!("unknown flag {spelling}"))?,
    };
    let (base, negative) = name
        .strip_prefix("no-")
        .map_or((name, false), |base| (base, true));
    let row = find_flag(rows, &parsed.command, name, base)?;
    let kind = row["kind"].as_str().unwrap_or("");
    // C2-T-007: --help and --version have no --no- form.
    if negative && matches!(base, "help" | "version") {
        return Err(format!("unknown flag --{name} for {}", parsed.command));
    }
    if kind == "switch" {
        if glued.is_some() {
            return Err(format!("--{name} takes no value"));
        }
        parsed.values.insert(base.into(), json!(!negative));
        return Ok(at);
    }
    if negative {
        return Err(format!("unknown flag --{name} for {}", parsed.command));
    }
    let (input, next) = match glued {
        Some(input) => (input, at),
        None => (
            arguments
                .get(at + 1)
                .ok_or_else(|| format!("missing value for --{name}"))?
                .as_str(),
            at + 1,
        ),
    };
    let value = read_flag_value(kind, name, input, row)?;
    if row["repeatable"] == true {
        parsed
            .values
            .entry(base.into())
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .unwrap()
            .push(value);
    } else {
        parsed.values.insert(base.into(), value);
    }
    Ok(next)
}
/// The long name of a short flag such as `-o` (C2-T-008).
fn short_flag<'a>(rows: &'a [Value], command: &str, spelling: &str) -> Option<&'a str> {
    let command = flags_command(command);
    rows.iter()
        .find(|row| {
            row["short"] == spelling
                && row["commands"]
                    .as_array()
                    .is_some_and(|c| c.iter().any(|c| c == command))
        })
        .and_then(|row| row["name"].as_str())
}
fn find_flag<'a>(
    rows: &'a [Value],
    command: &str,
    name: &str,
    base: &str,
) -> Result<&'a Value, String> {
    // `fix` is lint with fixes applied, so its own switch is not a flag of it.
    let own_switch = command == "fix" && base == "fix";
    (!own_switch)
        .then(|| {
            flag_row(rows, flags_command(command), base)
                .or_else(|| flag_row(rows, flags_command(command), name))
        })
        .flatten()
        .ok_or_else(|| format!("unknown flag --{name} for {command}"))
}
fn read_flag_value(kind: &str, name: &str, input: &str, row: &Value) -> Result<Value, String> {
    match kind {
        "count" => {
            if input.is_empty() || !input.bytes().all(|b| b.is_ascii_digit()) {
                return Err(format!("--{name} takes a count"));
            }
            Ok(json!(
                input
                    .parse::<usize>()
                    .map_err(|_| format!("--{name} takes a count"))?
            ))
        }
        "json" => serde_json::from_str(input).map_err(|_| format!("bad JSON for --{name}")),
        "enum" => {
            if !enum_flag_value(name, input, row) {
                if name == "to" && input == "carve" {
                    return Err("bad value for --to: carve; use carve fmt (source) or carve flatten (includes expanded)".into());
                }
                return Err(format!("bad value for --{name}: {input}"));
            }
            Ok(json!(input))
        }
        _ => Ok(json!(input)),
    }
}
fn enum_flag_value(name: &str, input: &str, row: &Value) -> bool {
    if name == "from" {
        IMPORT_FROM_VALUES.contains(&input)
    } else {
        row["values"]
            .as_array()
            .is_some_and(|values| values.iter().any(|value| value == input))
    }
}
/// C2-T-065: three file paths, and `--keep-layout` never with `--json`.
fn validate_merge(parsed: &Args) -> Result<(), String> {
    if parsed.files.len() != 3 || parsed.files.iter().any(|file| file == "-") {
        return Err("merge requires exactly three file paths: BASE OURS THEIRS".into());
    }
    if yes(parsed, "json") && yes(parsed, "keep-layout") {
        return Err("--keep-layout cannot be combined with --json".into());
    }
    Ok(())
}
fn validate_args(parsed: &Args) -> Result<(), String> {
    if parsed.command == "merge" {
        return validate_merge(parsed);
    }
    if parsed.command == "ast"
        && str_value(parsed, "view") == Some("render")
        && yes(parsed, "envelope")
    {
        return Err("--envelope needs --view parsed".into());
    }
    validate_modes(parsed)?;
    validate_format_output(parsed)?;
    validate_report_paths(parsed)?;
    validate_input(parsed)?;
    validate_directory(parsed)?;
    validate_include_root(parsed)?;
    Ok(())
}

/// C2-T-018: a named include root is checked before any document is read, whether or not it has an include.
fn validate_include_root(parsed: &Args) -> Result<(), String> {
    let Some(root) = str_value(parsed, "include-root") else {
        return Ok(());
    };
    if root.is_empty() {
        return Err("the include root is empty".into());
    }
    match std::fs::metadata(root) {
        Ok(meta) if meta.is_dir() => Ok(()),
        Ok(_) => Err(format!("the include root is not a directory: {root}")),
        Err(e) => Err(format!("the include root cannot be read: {e}")),
    }
}

fn yes(parsed: &Args, name: &str) -> bool {
    parsed.values.get(name) == Some(&json!(true))
}

fn validate_modes(parsed: &Args) -> Result<(), String> {
    if parsed.command == "fmt"
        && ["check", "diff", "write"]
            .iter()
            .filter(|name| yes(parsed, name))
            .count()
            > 1
    {
        return Err("--check, --diff and --write cannot be combined".into());
    }
    if parsed.command == "lint" || parsed.command == "fix" {
        let fixed = parsed.command == "fix" || yes(parsed, "fix");
        if yes(parsed, "llms") && (yes(parsed, "json") || fixed) {
            return Err("--llms cannot be combined with --json or --fix".into());
        }
        if yes(parsed, "write") && !fixed {
            return Err("--write needs --fix".into());
        }
        if yes(parsed, "json") && fixed && !yes(parsed, "write") {
            return Err("--json with --fix needs --write".into());
        }
    }
    Ok(())
}

fn validate_format_output(parsed: &Args) -> Result<(), String> {
    if parsed.command == "fmt"
        && parsed.values.contains_key("output")
        && (yes(parsed, "write") || yes(parsed, "check") || yes(parsed, "diff"))
    {
        return Err("--output cannot combine with --write, --check or --diff".into());
    }
    Ok(())
}

/// C2-T-015, C2-T-053: a report never replaces an input, the product or the other report.
fn validate_report_paths(parsed: &Args) -> Result<(), String> {
    let reports: Vec<&str> = ["report-includes", "report-losses"]
        .into_iter()
        .filter_map(|name| str_value(parsed, name))
        .filter(|path| *path != "-")
        .collect();
    for report in &reports {
        if str_value(parsed, "output").is_some_and(|out| written_to_one_file(report, out)) {
            return Err("output and report cannot share a path".into());
        }
        if parsed
            .files
            .iter()
            .any(|input| input != "-" && report_replaces(report, input))
        {
            return Err(format!("a report cannot replace an input: {report}"));
        }
    }
    if let [a, b] = reports[..]
        && written_to_one_file(a, b)
    {
        return Err("two reports cannot write the same path".into());
    }
    Ok(())
}

fn report_replaces(report: &str, path: &str) -> bool {
    absolute(report) == absolute(path) || !is_open_stream(report) && leads_to_one_file(report, path)
}

/// Either path may be an open stream, which is compared by its absolute path only.
fn written_to_one_file(a: &str, b: &str) -> bool {
    report_replaces(a, b) && report_replaces(b, a)
}

fn is_open_stream(path: &str) -> bool {
    // Behind the descriptor of a folder, `..` leads elsewhere than the text says.
    if Path::new(path)
        .components()
        .any(|part| part == std::path::Component::ParentDir)
    {
        return false;
    }
    let path = absolute(path);
    ["/dev/stdout", "/dev/stderr"]
        .iter()
        .any(|stream| path == Path::new(stream))
        // Only a number names a stream; a path below the descriptor of a folder names a file.
        || ["/dev/fd", "/proc/self/fd"].iter().any(|dir| {
            path.strip_prefix(dir)
                .ok()
                .and_then(Path::to_str)
                .is_some_and(|fd| !fd.is_empty() && fd.bytes().all(|byte| byte.is_ascii_digit()))
        })
}

fn validate_input(parsed: &Args) -> Result<(), String> {
    if parsed.values.contains_key("id-prefix")
        && str_value(parsed, "to").is_some_and(|to| to != "html")
    {
        return Err("--id-prefix applies to HTML output only".into());
    }
    if parsed.values.contains_key("color") && str_value(parsed, "to") != Some("ansi") {
        return Err("--color needs --to ansi".into());
    }
    // Only the HTML renderer reads the quotes of `carve.smartQuotes`.
    if parsed.values.contains_key("quote-locale")
        && str_value(parsed, "to").is_some_and(|to| to != "html")
    {
        return Err("--quote-locale applies to HTML output only".into());
    }
    if yes(parsed, "normalize") && yes(parsed, "from-ast") {
        return Err("--normalize needs source input".into());
    }
    if yes(parsed, "write") && parsed.files.iter().any(|file| file == "-") {
        return Err("--write cannot replace standard input".into());
    }
    if parsed.command == "import" && !parsed.values.contains_key("from") {
        return Err("import requires --from".into());
    }
    Ok(())
}

fn validate_directory(parsed: &Args) -> Result<(), String> {
    if parsed.command == "import" && parsed.values.contains_key("directory") {
        if str_value(parsed, "from") != Some("gfm")
            || !parsed.values.contains_key("output")
            || parsed.files != ["-"]
        {
            return Err(
                "directory import requires --from gfm --directory SOURCE --output TARGET".into(),
            );
        }
        for name in parsed.values.keys() {
            if !["from", "directory", "output", "strict-losses"].contains(&name.as_str()) {
                return Err(format!("--{name} is not supported for directory import"));
            }
        }
    }
    Ok(())
}

fn absolute(path: impl AsRef<Path>) -> std::path::PathBuf {
    let mut out = std::env::current_dir().unwrap_or_default();
    for part in path.as_ref().components() {
        use std::path::Component;
        match part {
            // Keeps the drive of a Windows path.
            Component::RootDir => out.push("/"),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(p) => out.push(p),
            Component::Prefix(p) => out.push(p.as_os_str()),
        }
    }
    out
}
fn value<'a>(args: &'a Args, name: &str) -> Option<&'a Value> {
    args.values.get(name)
}
fn bool_value(args: &Args, name: &str, default: bool) -> bool {
    value(args, name)
        .and_then(Value::as_bool)
        .unwrap_or(default)
}
fn str_value<'a>(args: &'a Args, name: &str) -> Option<&'a str> {
    value(args, name).and_then(Value::as_str)
}
fn read(path: &str) -> Result<Vec<u8>, i32> {
    let mut data = Vec::new();
    if path == "-" {
        std::io::stdin()
            .read_to_end(&mut data)
            .map_err(|e| fail("input-unreadable", e))?;
    } else {
        data = std::fs::read(path).map_err(|e| fail("input-unreadable", format!("{path}: {e}")))?;
    }
    Ok(data)
}
fn strict_text<'a>(path: &str, bytes: &'a [u8]) -> Result<&'a str, i32> {
    std::str::from_utf8(bytes).map_err(|_| {
        fail(
            "input-unreadable",
            format!("{}: a tree in JSON is not UTF-8", display(path)),
        )
    })
}
fn product(args: &Args, text: &str) -> Result<(), i32> {
    if args.values.contains_key("output") {
        args.product.borrow_mut().get_or_insert_default().push_str(text);
        args.product_parts.set(args.product_parts.get() + 1);
        Ok(())
    } else {
        output(text)
    }
}
fn output(text: &str) -> Result<(), i32> {
    std::io::stdout()
        .write_all(text.as_bytes())
        .map_err(|e| fail("output-unwritable", e))
}
fn report(path: &str, entries: &[Value]) -> Result<(), i32> {
    let content = format!("{}\n", json!({"files":entries}));
    if path == "-" {
        std::io::stderr()
            .write_all(content.as_bytes())
            .map_err(|e| fail("output-unwritable", e))
    } else {
        std::fs::write(path, content).map_err(|e| fail("output-unwritable", format!("{path}: {e}")))
    }
}
/// The path of the entry file from the root, both canonical. It may lead out of the root:
/// the includes of the entry still resolve from its own directory (C2-N-010).
fn entry_id(root: &Path, entry: &Path) -> String {
    let shared = root
        .components()
        .zip(entry.components())
        .take_while(|(a, b)| a == b)
        .count();
    if shared == 0 {
        // Another Windows drive: no relative path leads there.
        return entry.to_string_lossy().into_owned();
    }
    let up = root.components().skip(shared).map(|_| "..".into());
    let down = entry.components().skip(shared);
    up.chain(down.map(|part| part.as_os_str().to_string_lossy()))
        .collect::<Vec<_>>()
        .join("/")
}
fn includes(path: &str, args: &Args, options: &mut RenderOptions) -> Result<(), i32> {
    if !bool_value(args, "includes", true) {
        return Ok(());
    }
    let root = str_value(args, "include-root")
        .map(Path::new)
        .map(std::path::Path::to_path_buf)
        .or_else(|| {
            (path != "-").then(|| {
                Path::new(path)
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                    .unwrap_or(Path::new("."))
                    .to_path_buf()
            })
        });
    let Some(root) = root else {
        return Ok(());
    };
    let root = std::fs::canonicalize(&root)
        .map_err(|e| usage(format!("the include root cannot be read: {e}")))?;
    let resolver = crate::include::fs::resolver(&root).map_err(|_| {
        usage(format!(
            "the include root is not a directory: {}",
            root.display()
        ))
    })?;
    let mut inc = crate::include::Includes::new(resolver);
    if path != "-" {
        inc.file = std::fs::canonicalize(path)
            .ok()
            .map(|entry| entry_id(&root, &entry));
    }
    options.includes = Some(inc);
    Ok(())
}
fn options(args: &Args, path: &str) -> Result<RenderOptions, i32> {
    let mut result = RenderOptions::default();
    set_simple_options(args, &mut result)?;
    set_structure_options(args, &mut result)?;
    set_loss_options(args, &mut result)?;
    if matches!(
        args.command.as_str(),
        "render" | "ast" | "lint" | "fix" | "flatten" | "diagnostics"
    ) && !bool_value(args, "from-ast", false)
    {
        includes(path, args, &mut result)?;
    }
    Ok(result)
}
fn set_simple_options(args: &Args, options: &mut RenderOptions) -> Result<(), i32> {
    if let Some(prefix) = str_value(args, "id-prefix") {
        if !prefix
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~'))
        {
            return Err(usage(
                "--id-prefix contains a character outside ASCII letters, digits, hyphens, underscores, dots and tildes",
            ));
        }
        options.id_prefix = prefix.to_string();
    }
    options.raw_html = bool_value(args, "raw-html", options.raw_html);
    options.roundtrip = bool_value(args, "roundtrip", options.roundtrip);
    options.sections = bool_value(args, "sections", options.sections);
    options.smart_typography = bool_value(args, "smart-typography", options.smart_typography);
    options.source_lines = bool_value(args, "source-lines", options.source_lines);
    // Collection defers failure, but the retained reports still need the requested severity.
    options.strict_losses = args.command == "render" && bool_value(args, "strict-losses", false);
    if let Some(name) = str_value(args, "heading-ids") {
        options.heading_ids =
            name.parse::<api::HeadingIds>().ok().ok_or_else(|| usage("bad heading ids"))?;
    }
    if let Some(name) = str_value(args, "profile") {
        options.profile = name.parse::<api::Profile>().ok().ok_or_else(|| usage("bad profile"))?;
    }
    if let Some(name) = str_value(args, "soft-break") {
        options.soft_break =
            name.parse::<api::SoftBreak>().ok().ok_or_else(|| usage("bad soft break"))?;
    }
    if let Some(name) = str_value(args, "mode") {
        options.mode = if name == "static" {
            api::Mode::Static
        } else {
            api::Mode::Interactive
        };
    }
    Ok(())
}
fn set_structure_options(args: &Args, options: &mut RenderOptions) -> Result<(), i32> {
    if let Some(value) = value(args, "labels") {
        for (key, text) in string_map(value)? {
            options.labels.set(&key, text).map_err(usage)?;
        }
    }
    if let Some(value) = value(args, "symbols") {
        options.symbols = string_map(value)?;
    }
    if let Some(value) = value(args, "social") {
        let mut social = api::Social::default();
        social.mention_url = value
            .get("mentionUrl")
            .and_then(Value::as_str)
            .map(str::to_owned);
        social.tag_url = value
            .get("tagUrl")
            .and_then(Value::as_str)
            .map(str::to_owned);
        options.social = Some(social);
    }
    if let Some(value) = value(args, "url-policy") {
        options.url_policy = url_policy(value)?;
    }
    Ok(())
}
/// C2-H-128. A field that is not understood is refused: ignoring it could weaken the policy.
fn url_policy(value: &Value) -> Result<api::UrlPolicy, i32> {
    let Some(fields) = value.as_object() else {
        return Err(usage("option urlPolicy: not an object with a deny list or an allow list"));
    };
    if let Some(name) = fields.keys().find(|name| *name != "deny" && *name != "allow") {
        return Err(usage(format!("option urlPolicy: unknown field {name}")));
    }
    let list = |name: &str| {
        let Some(value) = fields.get(name) else {
            return Ok(None);
        };
        value
            .as_array()
            .and_then(|items| items.iter().map(|item| item.as_str().map(str::to_owned)).collect())
            .map(Some)
            .ok_or_else(|| usage(format!("option urlPolicy: {name} is not a list of strings")))
    };
    match (list("deny")?, list("allow")?) {
        (None, None) => Ok(api::UrlPolicy::default()),
        (Some(denied), None) => Ok(api::UrlPolicy::Deny(denied)),
        (None, Some(allowed)) => Ok(api::UrlPolicy::Allow(allowed)),
        (Some(_), Some(_)) => Err(usage("option urlPolicy: both a deny list and an allow list")),
    }
}
fn set_loss_options(args: &Args, options: &mut RenderOptions) -> Result<(), i32> {
    if let Some(codes) = value(args, "allow-loss").and_then(Value::as_array) {
        let rules: Value =
            serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/lint-rules.json"))).unwrap();
        // C2-T-027: an export code is a value of --allow-loss only for an export.
        let exporting = str_value(args, "to").is_some_and(|to| to != "html");
        for code in codes.iter().filter_map(Value::as_str) {
            let render_loss = rules["rules"]
                .as_array()
                .unwrap()
                .iter()
                .any(|rule| rule["id"] == code && rule["channel"] == "render-loss");
            let export_loss = exporting && crate::export::EXPORT_LOSS_CODES.iter().any(|loss| loss.as_str() == code);
            let known = api::DiagnosticCode::from_catalog(code);
            let Some(known) = known.filter(|_| render_loss || export_loss) else {
                return Err(usage(format!(
                    "{code} is no code of the render-loss channel"
                )));
            };
            options.allow_losses.push(known);
        }
    }
    if let Some(limit) = value(args, "max-render-losses").and_then(Value::as_u64) {
        options.max_losses =
            usize::try_from(limit).map_err(|_| usage("--max-render-losses is too large"))?;
    }
    set_heading_shift(args, options)
}
/// C2-H-208, C2-H-209: `--heading-shift` up to the maximum of its option
/// row, refused for the plain-text and ANSI exports.
fn set_heading_shift(args: &Args, options: &mut RenderOptions) -> Result<(), i32> {
    let Some(shift) = value(args, "heading-shift").and_then(Value::as_u64) else {
        return Ok(());
    };
    if let Some(target) = str_value(args, "to").filter(|t| matches!(*t, "plain" | "ansi")) {
        return Err(usage(format!(
            "--heading-shift does not apply to --to {target}"
        )));
    }
    let rows: Value = serde_json::from_str(include_str!("../../spec-data/options.json")).unwrap();
    let max = rows["options"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["name"] == "headingShift"))
        .and_then(|row| row["maximum"].as_u64())
        .unwrap_or(0);
    options.heading_shift = u8::try_from(shift)
        .ok()
        .filter(|n| u64::from(*n) <= max)
        .ok_or_else(|| usage(format!("--heading-shift takes a count from 0 to {max}")))?;
    Ok(())
}
fn string_map(v: &Value) -> Result<BTreeMap<String, String>, i32> {
    let Some(map) = v.as_object() else {
        return Err(usage("expected a JSON object"));
    };
    map.iter()
        .map(|(k, v)| {
            v.as_str()
                .map(|s| (k.clone(), s.into()))
                .ok_or_else(|| usage("expected text map values"))
        })
        .collect()
}
fn display(path: &str) -> &str {
    if path == "-" { "<stdin>" } else { path }
}
const POSITION_STEP: usize = 256;

struct Positions<'a> {
    bytes: &'a [u8],
    line_starts: Vec<usize>,
    marks: Vec<(usize, usize)>,
}

impl<'a> Positions<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        let mut line_starts = vec![0];
        for (at, byte) in bytes.iter().enumerate() {
            if *byte == b'\n' {
                line_starts.push(at + 1);
            }
        }
        if bytes.is_ascii() {
            return Self {
                bytes,
                line_starts,
                marks: Vec::new(),
            };
        }
        let mut marks = vec![(0, 0)];
        let mut at = 0;
        let mut count = 0;
        for chunk in bytes.utf8_chunks() {
            for ch in chunk.valid().chars() {
                at += ch.len_utf8();
                count += 1;
                while marks.len() * POSITION_STEP <= at {
                    marks.push((at, count));
                }
            }
            if !chunk.invalid().is_empty() {
                at += chunk.invalid().len();
                count += 1;
                while marks.len() * POSITION_STEP <= at {
                    marks.push((at, count));
                }
            }
        }
        Self {
            bytes,
            line_starts,
            marks,
        }
    }

    fn chars_before(&self, offset: usize) -> usize {
        if self.marks.is_empty() {
            return offset;
        }
        let mark = self.marks.partition_point(|(at, _)| *at <= offset) - 1;
        let (at, count) = self.marks[mark];
        count
            + String::from_utf8_lossy(&self.bytes[at..offset])
                .chars()
                .count()
    }

    fn place(&self, offset: usize) -> (usize, usize) {
        let offset = offset.min(self.bytes.len());
        let line = self.line_starts.partition_point(|start| *start <= offset);
        let start = self.line_starts[line - 1];
        (
            line,
            self.chars_before(offset) - self.chars_before(start) + 1
                - usize::from(
                    line == 1 && offset >= 3 && self.bytes.starts_with(&[0xef, 0xbb, 0xbf]),
                ),
        )
    }
}
