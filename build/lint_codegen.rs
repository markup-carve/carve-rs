//! Compiles every model expression to a Rust function during the build.
use serde_json::Value;
use std::collections::HashMap;
use std::fmt::Write;
use std::sync::OnceLock;

fn known_fields() -> &'static HashMap<String, String> {
    static FIELDS: OnceLock<HashMap<String, String>> = OnceLock::new();
    FIELDS.get_or_init(|| {
        include_str!("../src/lint/data_runtime.rs")
            .lines()
            .filter_map(|line| {
                let line = line.trim().strip_prefix("(\"")?;
                let (name, variant) = line.split_once("\", F::")?;
                Some((name.to_owned(), variant.trim_end_matches("),").to_owned()))
            })
            .collect()
    })
}

fn path_code(path: &str) -> String {
    if path.is_empty() {
        return "&[]".to_owned();
    }
    let segments = path
        .split('.')
        .enumerate()
        .map(|(at, part)| {
            if at == 0 && part == "item" {
                return "super::Seg::Item".to_owned();
            }
            if let Ok(index) = part.parse::<usize>() {
                return format!("super::Seg::At({index})");
            }
            if let Some(index) = part.strip_prefix('-').and_then(|n| n.parse::<usize>().ok()) {
                return format!("super::Seg::AtEnd({index})");
            }
            known_fields().get(part).map_or_else(
                || format!("super::Seg::Key({part:?})"),
                |variant| format!("super::Seg::Field(super::F::{variant})"),
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!("&[{segments}]")
}

/// `\s` of the model stands for the whitespace of the clause behind a rule (C2-B-165, C2-W-139): a colon fence is parted
/// from its word by a space or a tab, and a mark of inline text by a line break or a no-break space too.
pub(super) fn rule_whitespace(rule: &mut Value) {
    let spaces = match rule["id"].as_str() {
        Some("block-marker-as-text") => r" \t",
        Some("unclosed-inline-emphasis") => r" \t\n\u{a0}",
        _ => return,
    };
    pattern_whitespace(rule, spaces);
}

fn pattern_whitespace(value: &mut Value, spaces: &str) {
    match value {
        Value::Object(fields) => {
            for (name, field) in fields {
                match field.get_mut(1) {
                    Some(Value::String(pattern)) if name == "matches" => {
                        *pattern = with_spaces(pattern, spaces);
                    }
                    _ => {}
                }
                pattern_whitespace(field, spaces);
            }
        }
        Value::Array(items) => {
            for item in items {
                pattern_whitespace(item, spaces);
            }
        }
        _ => {}
    }
}

/// `pattern` with `spaces` for each `\s`, inside a character class too.
fn with_spaces(pattern: &str, spaces: &str) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut in_class = false;
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            in_class = c == '[' || (in_class && c != ']');
            out.push(c);
            continue;
        }
        match (chars.next(), in_class) {
            (Some('s'), true) => out.push_str(spaces),
            (Some('s'), false) => {
                let _ = write!(out, "[{spaces}]");
            }
            (Some('S'), false) => {
                let _ = write!(out, "[^{spaces}]");
            }
            (Some('S'), true) => panic!("\\S in a character class: {pattern}"),
            (next, _) => {
                out.push(c);
                out.extend(next);
            }
        }
    }
    out
}

pub(super) fn generate(model: &Value) -> String {
    let mut compiler = Compiler {
        code: String::new(),
        next: 0,
        next_site: 0,
        next_prefilter: 0,
        model,
        memo: HashMap::new(),
        sites: HashMap::new(),
    };
    let mut rows = Vec::new();
    for rule in model["rules"].as_array().expect("lint rules") {
        rows.push(compiler.rule(rule));
    }
    let _ = writeln!(
        compiler.code,
        "pub(crate) const PROGRAMS: &[Program] = &[\n{}\n];",
        rows.join(",\n")
    );
    compiler.code
}

struct Compiler<'a> {
    code: String,
    next: usize,
    next_site: usize,
    next_prefilter: usize,
    model: &'a Value,
    memo: HashMap<String, String>,
    sites: HashMap<String, usize>,
}

impl Compiler<'_> {
    fn rule(&mut self, rule: &Value) -> String {
        let prefilter = self.prefilter(rule);
        let lets: Vec<_> = rule["let"]
            .as_object()
            .into_iter()
            .flat_map(|m| m.keys())
            .cloned()
            .collect();
        let let_codes: Vec<_> = lets
            .iter()
            .map(|name| self.expr(&rule["let"][name], &lets))
            .collect();
        let when = self.opt_expr(rule.get("when"), &lets);
        let range_start = self.opt_expr(rule.get("range").and_then(|r| r.get("start")), &lets);
        let range_end = self.opt_expr(rule.get("range").and_then(|r| r.get("end")), &lets);
        let each = match rule.get("each") {
            None => "None".to_owned(),
            Some(each) => {
                let (kind, args) = if let Some(args) = each["pairs"].as_array() {
                    ("pairs", args)
                } else {
                    ("matches", each["matches"].as_array().expect("each matches"))
                };
                let subject = self.expr(&args[0], &lets);
                let pattern = args.get(1).and_then(Value::as_str).expect("each pattern");
                let mode = match args.get(2).and_then(Value::as_str) {
                    Some("strict") => "Strict",
                    Some("highlight") => "Highlight",
                    _ => "Loose",
                };
                let base = match args[0]["f"].as_str() {
                    Some("text" | "attribute_scan_text" | "template_text") => {
                        self.expr(&serde_json::json!({"f":"start"}), &lets)
                    }
                    Some("body") => self.expr(&serde_json::json!({"f":"body_start"}), &lets),
                    _ => self.expr(&Value::Null, &lets),
                };
                format!(
                    "Some(EachProgram {{ subject: {subject}, kind: {kind:?}, pattern: {pattern:?}, mode: crate::lint::pairs::Mode::{mode}, base: {base} }})"
                )
            }
        };
        let shared = rule["values"].as_object();
        let mut entries = Vec::new();
        for entry in rule["report"].as_array().expect("rule report") {
            let when = self.opt_expr(entry.get("when"), &lets);
            let start = self.opt_expr(entry.get("start"), &lets);
            let end = self.opt_expr(entry.get("end"), &lets);
            let mut values = shared.cloned().unwrap_or_default();
            if let Some(more) = entry["values"].as_object() {
                values.extend(more.clone());
            }
            let values = values
                .iter()
                .map(|(name, value)| {
                    let code = self.expr(value, &lets);
                    format!("({name:?}, {code})")
                })
                .collect::<Vec<_>>()
                .join(", ");
            let message = entry["message"].as_u64().unwrap_or(0);
            entries.push(format!("EntryProgram {{ when: {when}, start: {start}, end: {end}, message: {message}, values: &[{values}] }}"));
        }
        format!(
            "Program {{ lets: &[{}], when: {when}, range_start: {range_start}, range_end: {range_end}, each: {each}, entries: &[{}], prefilter: {prefilter} }}",
            let_codes.join(", "),
            entries.join(", ")
        )
    }

    fn prefilter(&mut self, rule: &Value) -> String {
        let name = format!("prefilter_{}", self.next_prefilter);
        self.next_prefilter += 1;
        let when = rule.get("when").map_or_else(
            || "None".to_owned(),
            |value| format!("Some({})", self.prefilter_expr(value)),
        );
        let entries = rule["report"].as_array().expect("rule reports").iter().map(|entry| {
            let when = entry.get("when").map_or_else(|| "None".to_owned(), |value| format!("Some({})", self.prefilter_expr(value)));
            format!("{{ let when = {when}; let quick = when.as_ref().map(super::entry_quick_tests).unwrap_or_default(); PrefilterEntry {{ when, quick }} }}")
        }).collect::<Vec<_>>().join(", ");
        let each_pattern = rule
            .get("each")
            .and_then(|each| each["matches"].as_array())
            .and_then(|items| items.get(1))
            .and_then(Value::as_str)
            .map_or_else(
                || "None".to_owned(),
                |pattern| format!("super::pattern({pattern:?}, \"\")"),
            );
        let _ = writeln!(
            self.code,
            "fn {name}() -> PrefilterBody {{ let when = {when}; let quick = when.as_ref().map(super::quick_tests).unwrap_or_default(); PrefilterBody {{ when, quick, entries: vec![{entries}], each_pattern: {each_pattern} }} }}"
        );
        name
    }

    fn prefilter_expr(&self, value: &Value) -> String {
        let Some(object) = value.as_object() else {
            return format!("Expr::Lit({})", literal(value));
        };
        let Some((op, arg)) = object
            .get_key_value("match")
            .or_else(|| object.iter().find(|(key, _)| key.as_str() != "at"))
        else {
            return "Expr::Unknown".to_owned();
        };
        let args = arg.as_array().map_or(&[][..], Vec::as_slice);
        let a = |at: usize| args.get(at).unwrap_or(&Value::Null);
        match op.as_str() {
            "f" => format!(
                "Expr::Field(super::path({:?}))",
                arg.as_str().expect("field path")
            ),
            "all" | "any" => {
                let values = args
                    .iter()
                    .map(|value| self.prefilter_expr(value))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "Expr::{}(vec![{values}])",
                    if op == "all" { "All" } else { "Any" }
                )
            }
            "not" => format!("Expr::Not(Box::new({}))", self.prefilter_expr(arg)),
            "eq" | "ne" | "lt" | "le" | "gt" | "ge" => {
                if matches!(op.as_str(), "eq" | "ne") && a(0)["f"] == "shape" && a(1).is_string() {
                    let shape = format!("Expr::ShapeIs({:?})", a(1).as_str().expect("shape"));
                    return if op == "eq" {
                        shape
                    } else {
                        format!("Expr::Not(Box::new({shape}))")
                    };
                }
                let cmp = match op.as_str() {
                    "eq" => "Eq",
                    "ne" => "Ne",
                    "lt" => "Lt",
                    "le" => "Le",
                    "gt" => "Gt",
                    _ => "Ge",
                };
                format!(
                    "Expr::Cmp(Cmp::{cmp}, Box::new(({}, {})))",
                    self.prefilter_expr(a(0)),
                    self.prefilter_expr(a(1))
                )
            }
            "in" => {
                let members = if let Some(name) = a(1).as_str() {
                    &self.model[name]
                } else {
                    a(1)
                };
                if !members.is_array() {
                    return "Expr::Unknown".to_owned();
                }
                let members = members
                    .as_array()
                    .expect("in set")
                    .iter()
                    .map(literal)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "Expr::In(Box::new({}), vec![{members}])",
                    self.prefilter_expr(a(0))
                )
            }
            "contains" | "starts" => format!(
                "Expr::{}(Box::new(({}, {})))",
                if op == "contains" {
                    "Contains"
                } else {
                    "Starts"
                },
                self.prefilter_expr(a(0)),
                self.prefilter_expr(a(1))
            ),
            "matches" => {
                let pattern = a(1).as_str().expect("matches pattern");
                let flags = a(2).as_str().unwrap_or("");
                format!(
                    "Expr::Matches {{ subject: Box::new({}), pattern: super::pattern({pattern:?}, {flags:?}) }}",
                    self.prefilter_expr(a(0))
                )
            }
            _ => "Expr::Unknown".to_owned(),
        }
    }

    fn opt_expr(&mut self, value: Option<&Value>, lets: &[String]) -> String {
        value.map_or_else(
            || "None".to_owned(),
            |value| format!("Some({})", self.expr(value, lets)),
        )
    }

    fn expr(&mut self, value: &Value, lets: &[String]) -> String {
        let key = format!("{}:{}", lets.join("\u{1f}"), value);
        if let Some(name) = self.memo.get(&key) {
            return name.clone();
        }
        let name = format!("expr_{}", self.next);
        self.next += 1;
        let body = self.body(value, lets);
        let _ = writeln!(
            self.code,
            "#[inline]\nfn {name}<'a>(e: &mut Eval<'_, 'a>) -> Val<'a> {{ {body} }}"
        );
        self.memo.insert(key, name.clone());
        name
    }

    fn body(&mut self, value: &Value, lets: &[String]) -> String {
        let Some(object) = value.as_object() else {
            return literal(value);
        };
        let (op, arg) = object
            .get_key_value("match")
            .or_else(|| object.iter().find(|(key, _)| key.as_str() != "at"))
            .expect("lint expression operator");
        let args = arg.as_array().map_or(&[][..], Vec::as_slice);
        let a = |i: usize| args.get(i).unwrap_or(&Value::Null);
        match op.as_str() {
            "f" => format!(
                "e.generated_field_path({})",
                path_code(arg.as_str().expect("field path"))
            ),
            "v" => {
                let index = lets
                    .iter()
                    .position(|name| Some(name.as_str()) == arg.as_str())
                    .expect("let name");
                format!("e.generated_variable({index})")
            }
            "match" => format!(
                "e.generated_match({:?}, {})",
                arg.as_str().expect("match group"),
                object.get("at").and_then(Value::as_str) == Some("end")
            ),
            "all" | "any" => {
                let codes = args.iter().map(|v| self.expr(v, lets)).collect::<Vec<_>>();
                let join = if op == "all" { " && " } else { " || " };
                let initial = if op == "all" { "true" } else { "false" };
                let condition = if codes.is_empty() {
                    initial.to_owned()
                } else {
                    codes
                        .iter()
                        .map(|f| format!("truth(&{f}(e))"))
                        .collect::<Vec<_>>()
                        .join(join)
                };
                format!("Val::Bool({condition})")
            }
            "not" => {
                let f = self.expr(arg, lets);
                format!("Val::Bool(!truth(&{f}(e)))")
            }
            "if" => {
                let [test, yes, no] = [
                    self.expr(a(0), lets),
                    self.expr(a(1), lets),
                    self.expr(a(2), lets),
                ];
                format!("if truth(&{test}(e)) {{ {yes}(e) }} else {{ {no}(e) }}")
            }
            "eq" | "ne" | "lt" | "le" | "gt" | "ge" => {
                let left = self.expr(a(0), lets);
                let right = self.expr(a(1), lets);
                format!(
                    "{{ let left = {left}(e); let right = {right}(e); e.generated_compare({op:?}, &left, &right) }}"
                )
            }
            "has" => format!(
                "Val::Bool(!e.generated_field_path({}).is_null())",
                path_code(arg.as_str().expect("has path"))
            ),
            "in" => {
                let subject = self.expr(a(0), lets);
                let members = if let Some(name) = a(1).as_str() {
                    &self.model[name]
                } else {
                    a(1)
                };
                if !members.is_array() {
                    let members = self.expr(members, lets);
                    return format!(
                        "{{ let subject = {subject}(e); let members = {members}(e); Val::Bool(e.generated_contains(&members, &subject)) }}"
                    );
                }
                let members = members
                    .as_array()
                    .expect("in set")
                    .iter()
                    .map(literal)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{{ let subject = {subject}(e); e.generated_in(&subject, &[{members}]) }}")
            }
            "contains" | "starts" | "sub" | "index_of" | "nth" | "join" | "column"
            | "extend_left" | "skip_right" => {
                let left = self.expr(a(0), lets);
                let right = self.expr(a(1), lets);
                format!("e.generated_binary({op:?}, ({left}, {right}))")
            }
            _ => self.body_extended(op, arg, lets),
        }
    }

    fn body_extended(&mut self, op: &str, arg: &Value, lets: &[String]) -> String {
        let args = arg.as_array().map_or(&[][..], Vec::as_slice);
        let a = |i: usize| args.get(i).unwrap_or(&Value::Null);
        match op {
            "matches" => {
                let subject = self.expr(a(0), lets);
                let pattern = a(1).as_str().expect("matches pattern");
                let flags = a(2).as_str().unwrap_or("");
                let base = a(0)["f"]
                    .as_str()
                    .and_then(|path| {
                        let (prefix, last) = path.rsplit_once('.').unwrap_or(("", path));
                        let field = match last {
                            "body" | "raw_body" => "body_start",
                            "text" => "start",
                            "opener_text" => "opener_start",
                            _ => return None,
                        };
                        Some(if prefix.is_empty() {
                            field.to_owned()
                        } else {
                            format!("{prefix}.{field}")
                        })
                    })
                    .map_or_else(
                        || "None".to_owned(),
                        |path| format!("Some({})", path_code(&path)),
                    );
                format!(
                    "{{ static PATTERN: std::sync::OnceLock<Option<super::Pattern>> = std::sync::OnceLock::new(); e.generated_matches({subject}, PATTERN.get_or_init(|| super::pattern({pattern:?}, {flags:?})).as_ref(), {base}) }}"
                )
            }
            "len" | "trim_end" | "words" | "text_from" | "json_escape" | "lower" | "nfc"
            | "fold" | "fold_space" | "quoted_list" | "plain_list" | "percent_decode"
            | "attribute_line" => {
                let item = self.expr(arg, lets);
                format!("e.generated_unary({op:?}, {item})")
            }
            "add" | "concat" => {
                let codes = args
                    .iter()
                    .map(|v| self.expr(v, lets))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("e.generated_sequence({op:?}, &[{codes}])")
            }
            "slice" => {
                let text = self.expr(a(0), lets);
                let from = self.expr(a(1), lets);
                let to = args.get(2).map_or_else(
                    || "None".to_owned(),
                    |v| format!("Some({})", self.expr(v, lets)),
                );
                format!("e.generated_slice({text}, {from}, {to})")
            }
            "some" | "count" | "find" => {
                let list = if let Some(path) = arg["in"].as_str() {
                    self.expr(&serde_json::json!({"f":path}), lets)
                } else {
                    self.expr(&arg["in"], lets)
                };
                let test = self.expr(&arg["where"], lets);
                let from = arg["from"].as_u64().unwrap_or(0);
                let field = path_code(arg["field"].as_str().unwrap_or(""));
                format!("e.generated_scan({op:?}, {list}, {test}, {from}, {field})")
            }
            "run" => format!("e.generated_run({:?})", arg.as_str().expect("run field")),
            "lookup" => self.lookup(arg, lets),
            _ => panic!("lint-model: unknown operator {op}"),
        }
    }

    fn lookup(&mut self, arg: &Value, lets: &[String]) -> String {
        let indexed = arg.get("key").is_none_or(item_only);
        let site = if indexed {
            self.site_for(arg, &arg["key"])
        } else {
            let site = self.next_site;
            self.next_site += 1;
            site
        };
        // A named lookup key is a field of each candidate record, not a string literal.
        let key = arg.get("key").map_or_else(
            || "None".to_owned(),
            |key| {
                let field = key.as_str().map_or_else(
                    || key.clone(),
                    |name| serde_json::json!({"f": format!("item.{name}")}),
                );
                self.opt_expr(Some(&field), lets)
            },
        );
        let value = self.opt_expr(arg.get("value"), lets);
        let from = self.opt_expr(arg.get("from"), lets);
        let over = arg["over"].as_str().unwrap_or("block");
        let types = arg["types"]
            .as_array()
            .map(|v| {
                v.iter()
                    .map(|s| format!("{:?}", s.as_str().expect("lookup type")))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        let field = arg["field"].as_str().unwrap_or("");
        let field = if field.is_empty() {
            "&[]".to_owned()
        } else {
            path_code(field)
        };
        let guard = if indexed { None } else { self.guard(arg, lets) };
        let guard = guard.unwrap_or_else(|| "None".to_owned());
        let side = if arg["before"] == true {
            -1
        } else {
            i8::from(arg["after"] == true)
        };
        format!(
            "e.generated_lookup(&GeneratedLookup {{ site: {site}, indexed: {indexed}, over: {over:?}, types: &[{types}], key: {key}, value: {value}, from: {from}, field: {field}, guard: {guard}, side: {side}, all: {} }})",
            arg["all"] == true
        )
    }

    fn site_for(&mut self, lookup: &Value, key: &Value) -> usize {
        let signature = format!("{}:{}:{key}", lookup["over"], lookup["types"]);
        if let Some(&site) = self.sites.get(&signature) {
            return site;
        }
        let site = self.next_site;
        self.next_site += 1;
        self.sites.insert(signature, site);
        site
    }

    fn guard(&mut self, arg: &Value, lets: &[String]) -> Option<String> {
        let [test, item_key, miss] = arg["key"]["if"].as_array()?.as_slice() else {
            return None;
        };
        if !item_only(item_key) || miss.is_array() || miss.is_object() {
            return None;
        }
        let mut context = Vec::new();
        if !external_refs(test, &mut context) || context.is_empty() {
            return None;
        }
        let site = self.site_for(arg, item_key);
        let test = self.expr(test, lets);
        let key = self.expr(item_key, lets);
        let miss = self.expr(miss, lets);
        let context = context
            .iter()
            .map(|value| self.expr(value, lets))
            .collect::<Vec<_>>()
            .join(", ");
        Some(format!(
            "Some(GeneratedGuard {{ site: {site}, test: {test}, key: {key}, miss: {miss}, context: &[{context}] }})"
        ))
    }
}

/// The parts of a guard that read no candidate, each as large as possible: a match stands for its text, not its offsets.
fn external_refs(value: &Value, refs: &mut Vec<Value>) -> bool {
    match value {
        Value::Object(_) if candidate_free(value) && reads_subject(value) => {
            if !refs.contains(value) {
                refs.push(value.clone());
            }
            true
        }
        Value::Array(values) => values.iter().all(|value| external_refs(value, refs)),
        Value::Object(object) => {
            if object.contains_key("lookup") || object.contains_key("run") {
                return false;
            }
            object.values().all(|value| external_refs(value, refs))
        }
        _ => true,
    }
}

fn is_item(field: &str) -> bool {
    field == "item" || field.starts_with("item.")
}

fn candidate_free(value: &Value) -> bool {
    match value {
        Value::Array(values) => values.iter().all(candidate_free),
        Value::Object(object) => object.iter().all(|(name, value)| {
            let reads_candidate =
                matches!(name.as_str(), "lookup" | "run" | "some" | "count" | "find")
                    || (name == "f" && value.as_str().is_some_and(is_item));
            !reads_candidate && candidate_free(value)
        }),
        _ => true,
    }
}

fn reads_subject(value: &Value) -> bool {
    match value {
        Value::Array(values) => values.iter().any(reads_subject),
        Value::Object(object) => object.iter().any(|(name, value)| {
            matches!(name.as_str(), "v" | "match" | "f") || reads_subject(value)
        }),
        _ => false,
    }
}

fn item_only(value: &Value) -> bool {
    match value {
        Value::Array(values) => values.iter().all(item_only),
        Value::Object(object) => object.iter().all(|(name, value)| {
            if name == "f" {
                return value
                    .as_str()
                    .is_some_and(|field| field == "item" || field.starts_with("item."));
            }
            if name == "lookup" {
                // A first-match lookup ignores its placement. A relative lookup
                // needs an explicit candidate-only `from`: the default reads the
                // outer subject and cannot be shared in the outer index.
                let relative = value["before"] == true || value["after"] == true;
                return (!relative || value.get("from").is_some()) && item_only(value);
            }
            if name == "v" || name == "run" || name == "match" {
                return false;
            }
            item_only(value)
        }),
        _ => true,
    }
}

fn literal(value: &Value) -> String {
    match value {
        Value::Null => "Val::Null".to_owned(),
        Value::Bool(v) => format!("Val::Bool({v})"),
        Value::Number(v) => format!("Val::Num({})", v.as_i64().unwrap_or(0)),
        Value::String(v) => format!("Val::Str(std::borrow::Cow::Borrowed({v:?}))"),
        _ => panic!("lint-model: unsupported literal {value}"),
    }
}
