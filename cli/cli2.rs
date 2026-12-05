//! The 0.2 command-line contract in spec/0.2/tooling.md.
use carve::api::{
    self, Carve, Entry, FormatOptions, ImportOptions, LintOptions, LossOptions, Options,
    WriteOptions,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt::Write as _;
use std::io::{IsTerminal, Read, Write};
use std::path::Path;

const IMPORT_FROM_VALUES: &[&str] = &["html", "markdown", "gfm", "djot"];

#[derive(Default)]
struct Args {
    command: String,
    files: Vec<String>,
    values: BTreeMap<String, Value>,
    help: bool,
    version: bool,
}

fn fail(category: &str, message: impl std::fmt::Display) -> i32 {
    eprintln!("carve[{category}]: {message}");
    if matches!(
        category,
        "render-loss" | "writer-refused" | "import-tree-invalid"
    ) {
        1
    } else {
        2
    }
}
fn api_fail(error: api::Error) -> i32 {
    fail(error.category(), error)
}
fn usage(message: impl std::fmt::Display) -> i32 {
    fail("usage", message)
}
fn flag_rows() -> Vec<Value> {
    // Only the flags: the other sections of cli.json are skipped, not built.
    #[derive(serde::Deserialize)]
    struct Rows {
        flags: Vec<Value>,
    }
    serde_json::from_str::<Rows>(include_str!("../spec-data/cli.json"))
        .unwrap()
        .flags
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
            arg => {
                if !parse_special_flag(arg, arguments, &mut at, command, &mut parsed)? {
                    let rows = rows.get_or_insert_with(flag_rows);
                    at = read_flag(arguments, at, rows, &mut parsed)?;
                }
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

fn parse_special_flag(
    arg: &str,
    arguments: &[String],
    at: &mut usize,
    command: &str,
    parsed: &mut Args,
) -> Result<bool, String> {
    if parse_color_flag(arg, command, parsed) {
        return Ok(true);
    }
    match arg {
        "-o" if ["render", "fmt", "import", "flatten"].contains(&command) => {
            *at += 1;
            let path = arguments
                .get(*at)
                .ok_or_else(|| "missing value for -o".to_string())?;
            parsed.values.insert("output".into(), json!(path));
        }
        "-w" if ["fmt", "lint", "fix"].contains(&command) => {
            parsed.values.insert("write".into(), json!(true));
        }
        _ => return parse_context_flag(arg, arguments, at, command, parsed),
    }
    Ok(true)
}

fn parse_color_flag(arg: &str, command: &str, parsed: &mut Args) -> bool {
    if command != "render" {
        return false;
    }
    let enabled = match arg {
        "--color" => true,
        "--no-color" => false,
        _ => return false,
    };
    parsed.values.insert("color".into(), json!(enabled));
    true
}

fn parse_context_flag(
    arg: &str,
    arguments: &[String],
    at: &mut usize,
    command: &str,
    parsed: &mut Args,
) -> Result<bool, String> {
    match arg {
        // Engine flag (C2-T-003), the 0.1 spelling of the `locale` of
        // `carve.smartQuotes` (carve-rs#4838).
        "--quote-locale" if command == "render" => {
            *at += 1;
            let locale = arguments
                .get(*at)
                .ok_or("--quote-locale requires a locale")?;
            parsed.values.insert("quote-locale".into(), json!(locale));
        }
        arg if command == "render" && arg.starts_with("--quote-locale=") => {
            parsed
                .values
                .insert("quote-locale".into(), json!(&arg[15..]));
        }
        // Engine flag (C2-T-003): dollar math with the 0.1 rules (carve#7155).
        "--math" if command == "import" => {
            parsed.values.insert("math".into(), json!(true));
        }
        "--directory" if command == "import" => {
            *at += 1;
            let path = arguments.get(*at).ok_or("missing value for --directory")?;
            parsed.values.insert("directory".into(), json!(path));
        }
        arg if command == "import" && arg.starts_with("--directory=") => {
            parsed.values.insert("directory".into(), json!(&arg[12..]));
        }
        _ => return Ok(false),
    }
    Ok(true)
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
    let name = spelling
        .strip_prefix("--")
        .ok_or_else(|| format!("unknown flag {spelling}"))?;
    let (base, negative) = name
        .strip_prefix("no-")
        .map_or((name, false), |base| (base, true));
    let row = find_flag(rows, &parsed.command, name, base)?;
    let kind = if name == "to" {
        "enum"
    } else {
        row["kind"].as_str().unwrap_or("")
    };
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
fn find_flag<'a>(
    rows: &'a [Value],
    command: &str,
    name: &str,
    base: &str,
) -> Result<&'a Value, String> {
    flag_row(rows, if command == "fix" { "lint" } else { command }, base)
        .or_else(|| flag_row(rows, command, name))
        .or_else(|| (command == "render" && name == "to").then_some(&Value::Null))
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
    if name == "to" {
        ["html", "markdown", "plain", "ansi"].contains(&input)
    } else if name == "from" {
        IMPORT_FROM_VALUES.contains(&input)
    } else {
        row["values"]
            .as_array()
            .is_some_and(|values| values.iter().any(|value| value == input))
    }
}
fn validate_args(parsed: &Args) -> Result<(), String> {
    if parsed.command == "ast"
        && str_value(parsed, "view") == Some("render")
        && yes(parsed, "envelope")
    {
        return Err("--envelope needs --view parsed".into());
    }
    validate_modes(parsed)?;
    validate_format_output(parsed)?;
    validate_output_report(parsed)?;
    validate_input(parsed)?;
    validate_directory(parsed)?;
    validate_report_pair(parsed)?;
    Ok(())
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

fn validate_output_report(parsed: &Args) -> Result<(), String> {
    if let Some(out) = str_value(parsed, "output") {
        for report in ["report-includes", "report-losses"] {
            if let Some(path) = str_value(parsed, report)
                && path != "-"
                && absolute(out) == absolute(path)
            {
                return Err("output and report cannot share a path".into());
            }
        }
    }
    Ok(())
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

fn validate_report_pair(parsed: &Args) -> Result<(), String> {
    if let (Some(a), Some(b)) = (
        str_value(parsed, "report-includes"),
        str_value(parsed, "report-losses"),
    ) && a != "-"
        && b != "-"
        && absolute(a) == absolute(b)
    {
        return Err("two reports cannot write the same path".into());
    }
    Ok(())
}

fn absolute(path: &str) -> std::path::PathBuf {
    let mut out = std::env::current_dir().unwrap_or_default();
    for part in Path::new(path).components() {
        use std::path::Component;
        match part {
            Component::RootDir => out = Path::new("/").to_path_buf(),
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
    if let Some(path) = str_value(args, "output") {
        use std::fs::OpenOptions;
        OpenOptions::new()
            .append(true)
            .open(path)
            .and_then(|mut file| file.write_all(text.as_bytes()))
            .map_err(|e| fail("output-unwritable", format!("{path}: {e}")))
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
fn includes(path: &str, args: &Args, options: &mut Options) -> Result<(), i32> {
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
    let resolver = carve::include::fs::resolver(&root).map_err(|e| usage(format!("{e:?}")))?;
    let mut inc = carve::include::Includes::new(resolver);
    if path != "-" {
        inc.file = std::fs::canonicalize(path).ok().and_then(|p| {
            p.strip_prefix(&root)
                .ok()
                .map(|s| s.to_string_lossy().replace('\\', "/"))
        });
    }
    options.includes = Some(inc);
    Ok(())
}
fn options(args: &Args, path: &str) -> Result<Options, i32> {
    let mut result = Options::default();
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
fn set_simple_options(args: &Args, options: &mut Options) -> Result<(), i32> {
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
    // The CLI applies the strict loss gate after the allow list.
    options.strict_losses = false;
    if let Some(name) = str_value(args, "heading-ids") {
        options.heading_ids =
            api::HeadingIds::from_name(name).ok_or_else(|| usage("bad heading ids"))?;
    }
    if let Some(name) = str_value(args, "profile") {
        options.profile = api::Profile::from_name(name).ok_or_else(|| usage("bad profile"))?;
    }
    if let Some(name) = str_value(args, "soft-break") {
        options.soft_break =
            api::SoftBreak::from_name(name).ok_or_else(|| usage("bad soft break"))?;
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
fn set_structure_options(args: &Args, options: &mut Options) -> Result<(), i32> {
    if let Some(value) = value(args, "labels") {
        options.labels.extend(string_map(value)?);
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
fn url_policy(value: &Value) -> Result<api::UrlPolicy, i32> {
    if value.as_object().is_some_and(serde_json::Map::is_empty) {
        return Ok(api::UrlPolicy::default());
    }
    if let Some(allowed) = value.get("allow").and_then(Value::as_array) {
        return Ok(api::UrlPolicy::Allow(
            allowed
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
        ));
    }
    if let Some(denied) = value.get("deny").and_then(Value::as_array) {
        return Ok(api::UrlPolicy::Deny(
            denied
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
        ));
    }
    Err(usage("bad url policy"))
}
fn set_loss_options(args: &Args, options: &mut Options) -> Result<(), i32> {
    if let Some(codes) = value(args, "allow-loss").and_then(Value::as_array) {
        let rules: Value =
            serde_json::from_str(include_str!("../spec-data/lint-rules.json")).unwrap();
        for code in codes.iter().filter_map(Value::as_str) {
            if !rules["rules"]
                .as_array()
                .unwrap()
                .iter()
                .any(|rule| rule["id"] == code && rule["channel"] == "render-loss")
                && !carve::export::EXPORT_LOSS_CODES.contains(&code)
            {
                return Err(usage(format!(
                    "{code} is no code of the render-loss channel"
                )));
            }
            options.allow_losses.push(code.into());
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
fn set_heading_shift(args: &Args, options: &mut Options) -> Result<(), i32> {
    let Some(shift) = value(args, "heading-shift").and_then(Value::as_u64) else {
        return Ok(());
    };
    if let Some(target) = str_value(args, "to").filter(|t| matches!(*t, "plain" | "ansi")) {
        return Err(usage(format!(
            "--heading-shift does not apply to --to {target}"
        )));
    }
    let rows: Value = serde_json::from_str(include_str!("../spec-data/options.json")).unwrap();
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
/// C2-N-087: the text of each included file an entry names, to count its line and column in.
fn included_sources(
    entries: &[Entry],
    includes: Option<&carve::include::Includes>,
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
        let request = carve::include::Request::new(name, None, &options, None);
        if let Ok((bytes, _)) = (includes.resolver)(&request) {
            sources.insert(name.to_string(), bytes);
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
    includes: Option<&carve::include::Includes>,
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
fn lines(
    path: &str,
    bytes: &[u8],
    entries: &[Entry],
    stderr: bool,
    includes: Option<&carve::include::Includes>,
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
        if line == 0 {
            let _ = writeln!(text, "{name}: {} {} {}", e.severity, e.code, e.message);
        } else {
            let _ = writeln!(
                text,
                "{name}:{line}:{column}: {} {} {}",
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
    includes: Option<&carve::include::Includes>,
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
        let tree = api::decode_tree(input).map_err(api_fail)?;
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
            let quotes = api::extensions::smart_quotes(&quote_options);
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
        let rows: Value = serde_json::from_str(include_str!("../spec-data/extensions.json"))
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
fn one(
    args: &Args,
    standard: &StandardExtensions,
    path: &str,
    bytes: &[u8],
    loss_reports: &mut Vec<Value>,
    include_reports: &mut Vec<Value>,
    diagnostics: &mut Vec<Value>,
) -> Result<i32, i32> {
    let host = &standard.host;
    let opts = options(args, path)?;
    match args.command.as_str() {
        "ast" => ast_file(args, path, bytes, host, &opts, include_reports),
        "diagnostics" => {
            diagnostics_file(args, path, bytes, host, &opts, include_reports, diagnostics)
        }
        "lint" | "fix" => lint_file(args, standard, path, bytes, &opts, diagnostics),
        "flatten" => flatten_file(args, path, bytes, host, &opts),
        "fmt" => fmt_file(args, standard, path, bytes),
        "import" => import_file(args, path, bytes, host, &opts, loss_reports),
        "migrate-ast" => migrate_file(path, bytes),
        _ => render_file(
            args,
            path,
            bytes,
            standard,
            &opts,
            loss_reports,
            include_reports,
        ),
    }
}

fn ast_file(
    args: &Args,
    path: &str,
    bytes: &[u8],
    host: &Carve,
    opts: &Options,
    include_reports: &mut Vec<Value>,
) -> Result<i32, i32> {
    if str_value(args, "view") == Some("render") {
        let view = host.render_view(bytes, opts).map_err(api_fail)?;
        let mut view = serde_json::to_value(view).map_err(|error| {
            eprintln!("carve[ast]: {error}");
            2
        })?;
        if !bool_value(args, "positions", true) {
            omit_view_positions(&mut view);
        }
        output(&format!("{view}\n"))?;
        if str_value(args, "report-includes").is_some() {
            let tree = host.parse(bytes, opts).map_err(api_fail)?;
            include_reports.push(include_report(path, &tree));
        }
        return Ok(0);
    }
    let tree = host.parse(bytes, opts).map_err(api_fail)?;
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
    opts: &Options,
    include_reports: &mut Vec<Value>,
    diagnostics: &mut Vec<Value>,
) -> Result<i32, i32> {
    let parsed = host.parse_with_diagnostics(bytes, opts).map_err(api_fail)?;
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
            let tree = carve::tree_json(replacement, &carve::Options::default());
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
        let (candidates, order, headings) = collect_fix_candidates(&source, options)?;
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
                carve::lint::fix_heading_ids(&source, Some(options), &headings)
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
    opts: &Options,
) -> Result<i32, i32> {
    let parsed = host.parse_with_diagnostics(bytes, opts).map_err(api_fail)?;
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
    let flat_tree = api::decode_tree(&expanded.to_string()).map_err(api_fail)?;
    let flattened = host
        .write(&flat_tree, &WriteOptions::default())
        .map_err(api_fail)?;
    let expanded_html = host
        .render_tree(&parsed.tree, &Options::default())
        .map_err(api_fail)?;
    let flat_html = host
        .render(flattened.as_str(), &Options::default())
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
    opts: &Options,
    diagnostics: &mut Vec<Value>,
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
    let (entries, suppressed) =
        api::lint_with_suppressed(source.as_slice(), &lint_opts).map_err(api_fail)?;
    let entries: Vec<Entry> = entries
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
    if bool_value(args, "json", false) {
        diagnostics.push(loss_report(
            path,
            &entries,
            &source,
            suppressed,
            opts.includes.as_ref(),
        ));
    } else {
        lines(
            path,
            &source,
            &entries,
            fixed && !bool_value(args, "write", false),
            opts.includes.as_ref(),
        )?;
    }
    Ok(lint_exit_status(args, &entries))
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

/// A writer loss of C2-W-134, except the `lang` or `dir` of the document node,
/// which is reported but never refuses an import (C2-T-034).
fn is_refusing_loss(entry: &Entry) -> bool {
    match entry.code.as_str() {
        "writer-refused" | "structure-unspellable" => true,
        "field-unspellable" => !matches!(entry.path.as_deref(), Some("/lang" | "/dir")),
        _ => false,
    }
}

/// C2-T-034: the CLI gates the file. Under `--strict-losses` any loss fails
/// it with `render-loss`; without it a C2-W-134 writer loss fails it with
/// `writer-refused`. An allowed code is no loss (C2-T-025, carve#6746) and
/// fails neither. A failed file writes no source.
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
    let writer_loss = losses.iter().any(is_refusing_loss);
    let lost = !losses.is_empty();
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
    let failure = if strict && lost {
        Some("render-loss")
    } else if writer_loss {
        Some("writer-refused")
    } else {
        None
    };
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
    let mut export = carve::export::ExportOptions::from_render(&writer_render);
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
    let mut out = format!("Usage: carve {command} [FLAG...] [FILE...]\n");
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
    for (name, kind) in flags {
        let _ = writeln!(out, "  --{name} {kind}");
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
    let mut losses = Vec::new();
    let mut includes = Vec::new();
    let mut diagnostics = Vec::new();
    for (path, staged_bytes) in args.files.iter().zip(staged) {
        let bytes = match staged_bytes {
            Some(bytes) => bytes,
            None => match read(path) {
                Ok(bytes) => bytes,
                Err(code) => return code,
            },
        };
        match one(
            &args,
            &standard,
            path,
            &bytes,
            &mut losses,
            &mut includes,
            &mut diagnostics,
        ) {
            Ok(code) => status = status.max(code),
            Err(1) => status = status.max(1),
            Err(code) => return code,
        }
    }
    finish_run_output(&args, status, &losses, &includes, &diagnostics)
}

fn run_directory(args: &Args, source: &str) -> i32 {
    match crate::migrate_directory::run(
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
) -> i32 {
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
                eprintln!("carve region: unknown option: {flag}");
                return 2;
            }
            _ => operands.push(arg.as_str()),
        }
    }
    if operands.is_empty() || operands.len() > 2 {
        eprintln!("carve region: expected NAME [file]");
        return 2;
    }
    let name = operands[0];
    let file = operands.get(1).copied().unwrap_or("-");
    let bytes = match read(file) {
        Ok(bytes) => bytes,
        Err(code) => return code,
    };
    let source = String::from_utf8_lossy(&bytes);
    if let Ok((start, end)) = carve::include::region_lines(&source, name, code) {
        output(&format!("{}\n", json!({"start":start,"end":end}))).map_or_else(|code| code, |()| 0)
    } else {
        eprintln!("carve region: include-region-invalid");
        1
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
                let bundle = api::extensions::spoiler();
                host.register(if render {
                    bundle
                } else {
                    bundle.without_renderers()
                })
            }
            ("carve.tabs", Some(mode)) if render => host.enable_standard_tabs_renderer(mode),
            ("carve.cite", Some(mode)) if render => host.enable_standard_cite_renderer(mode),
            ("carve.smartQuotes", _) => {
                let mut quote_options = api::extensions::SmartQuotesOptions::default();
                quote_options.locale = setting("locale")
                    .or_else(|| str_value(args, "quote-locale"))
                    .map(str::to_string);
                host.register(api::extensions::smart_quotes(&quote_options))
            }
            // An extension with no standard renderer (C2-X-058) keeps its fallback.
            _ if render => host
                .enable_standard(name, true)
                .or_else(|_| host.enable_standard(name, false)),
            _ => host.enable_standard(name, false),
        };
        enabled.map_err(|e| usage(format!("{name}: {e}")))?;
    }
    Ok(host)
}

fn skip_standard_extension(rows: &[Value], name: &str) -> bool {
    catalog_row(rows, name).is_some_and(|r| r.get("matcher").is_none() && r["transform"] != true)
}

type FixCandidates = BTreeMap<(usize, usize), Vec<(String, String)>>;

fn collect_fix_candidates(
    source: &str,
    options: &LintOptions,
) -> Result<(FixCandidates, Vec<String>, BTreeSet<usize>), i32> {
    let entries = api::lint(source.as_bytes(), options).map_err(api_fail)?;
    let mut candidates = FixCandidates::new();
    let mut order = Vec::new();
    let mut headings = BTreeSet::new();
    for entry in entries {
        let Some(range) = entry.range else {
            continue;
        };
        if entry.code == "snippet-in-heading-id" && entry.file.is_none() {
            headings.insert(range.start_offset);
        }
        let Some(slice) = source.get(range.start_offset..range.end_offset) else {
            continue;
        };
        if let Some(replacement) = fix_fragment(entry.code.as_str(), slice)
            && replacement != slice
        {
            if !order.iter().any(|code| code == entry.code.as_str()) {
                order.push(entry.code.to_string());
            }
            let start = if entry.code == "heading-closing-hashes"
                && range.start_offset > 0
                && source.as_bytes()[range.start_offset - 1] == b' '
            {
                range.start_offset - 1
            } else {
                range.start_offset
            };
            candidates
                .entry((start, range.end_offset))
                .or_default()
                .push((entry.code.to_string(), replacement));
        }
    }
    Ok((candidates, order, headings))
}

fn lint_options(
    args: &Args,
    standard: &StandardExtensions,
    opts: &Options,
) -> Result<LintOptions, i32> {
    let mut lint_opts = LintOptions::default();
    lint_opts.includes.clone_from(&opts.includes);
    lint_opts.heading_ids = opts.heading_ids;
    lint_opts.raw_html = opts.raw_html;
    lint_opts.extensions.clone_from(&standard.names);
    if let Some(rules) = value(args, "rules") {
        lint_opts.rules = rule_states(rules)?;
    }
    if let Some(platforms) = value(args, "platforms") {
        lint_opts.platforms = platform_names(platforms)?;
    }
    lint_opts.upgrade = bool_value(args, "upgrade", false);
    Ok(lint_opts)
}

/// C2-T-010: a value of the wrong type is refused; `api::lint` checks the ids and states.
fn rule_states(v: &Value) -> Result<std::collections::HashMap<String, String>, i32> {
    let Some(map) = v.as_object() else {
        return Err(usage("option rules: not a map"));
    };
    map.iter()
        .map(|(id, state)| match state.as_str() {
            Some(state) => Ok((id.clone(), state.to_owned())),
            None => Err(usage(format!("option rules: invalid rule {id}"))),
        })
        .collect()
}

fn platform_names(v: &Value) -> Result<Vec<String>, i32> {
    v.as_array()
        .and_then(|items| {
            items
                .iter()
                .map(|item| item.as_str().map(str::to_owned))
                .collect()
        })
        .ok_or_else(|| usage("option platforms: not a list of supported platform names"))
}

fn stage_output(args: &Args) -> Result<Vec<Option<Vec<u8>>>, i32> {
    let mut staged = vec![None; args.files.len()];
    if let Some(path) = str_value(args, "output") {
        for (index, input) in args.files.iter().enumerate() {
            if input != "-" && absolute(input) == absolute(path) {
                staged[index] = Some(read(input)?);
            }
        }
        if let Err(e) = std::fs::write(path, "") {
            return Err(fail("output-unwritable", e));
        }
    }
    Ok(staged)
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
