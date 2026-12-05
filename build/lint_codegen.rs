//! Compiles every model expression to a Rust function during the build.
use serde_json::Value;
use std::collections::HashMap;
use std::fmt::Write;

pub(super) fn generate(model: &Value) -> String {
    let mut compiler = Compiler {
        code: String::new(),
        next: 0,
        next_site: 0,
        model,
        memo: HashMap::new(),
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
    model: &'a Value,
    memo: HashMap<String, String>,
}

impl Compiler<'_> {
    fn rule(&mut self, rule: &Value) -> String {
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
                let strict = args.get(2).and_then(Value::as_str) == Some("strict");
                let base = match args[0]["f"].as_str() {
                    Some("text") => self.expr(&serde_json::json!({"f":"start"}), &lets),
                    Some("body") => self.expr(&serde_json::json!({"f":"body_start"}), &lets),
                    _ => self.expr(&Value::Null, &lets),
                };
                format!(
                    "Some(EachProgram {{ subject: {subject}, kind: {kind:?}, pattern: {pattern:?}, strict: {strict}, base: {base} }})"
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
            "Program {{ lets: &[{}], when: {when}, range_start: {range_start}, range_end: {range_end}, each: {each}, entries: &[{}] }}",
            let_codes.join(", "),
            entries.join(", ")
        )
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
            "#[inline]\nfn {name}<'r, 'a>(e: &mut Eval<'r, 'a>) -> Val<'a> {{ {body} }}"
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
        let args = arg.as_array().map(Vec::as_slice).unwrap_or(&[]);
        let a = |i: usize| args.get(i).unwrap_or(&Value::Null);
        match op.as_str() {
            "f" => format!(
                "{{ static PATH: std::sync::OnceLock<super::Path> = std::sync::OnceLock::new(); e.generated_field_path(PATH.get_or_init(|| super::path({:?}))) }}",
                arg.as_str().expect("field path")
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
                    "{{ let left = {left}(e); let right = {right}(e); e.generated_compare({op:?}, left, right) }}"
                )
            }
            "has" => format!(
                "{{ static PATH: std::sync::OnceLock<super::Path> = std::sync::OnceLock::new(); Val::Bool(!e.generated_field_path(PATH.get_or_init(|| super::path({:?}))).is_null()) }}",
                arg.as_str().expect("has path")
            ),
            "in" => {
                let subject = self.expr(a(0), lets);
                let members = if let Some(name) = a(1).as_str() {
                    &self.model[name]
                } else {
                    a(1)
                };
                let members = members
                    .as_array()
                    .expect("in set")
                    .iter()
                    .map(literal)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{{ let subject = {subject}(e); e.generated_in(subject, &[{members}]) }}")
            }
            "contains" | "starts" | "sub" | "index_of" | "nth" | "join" | "column"
            | "extend_left" | "skip_right" => {
                let left = self.expr(a(0), lets);
                let right = self.expr(a(1), lets);
                format!("e.generated_binary({op:?}, {left}, {right})")
            }
            "matches" => {
                let subject = self.expr(a(0), lets);
                let pattern = a(1).as_str().expect("matches pattern");
                let flags = a(2).as_str().unwrap_or("");
                let base = a(0)["f"].as_str().unwrap_or("");
                format!(
                    "{{ static PATTERN: std::sync::OnceLock<super::Pattern> = std::sync::OnceLock::new(); e.generated_matches({subject}, PATTERN.get_or_init(|| super::pattern({pattern:?}, {flags:?}).expect(\"pinned pattern\")), {base:?}) }}"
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
                let field = arg["field"].as_str().unwrap_or("");
                format!("e.generated_scan({op:?}, {list}, {test}, {from}, {field:?})")
            }
            "run" => format!("e.generated_run({:?})", arg.as_str().expect("run field")),
            "lookup" => self.lookup(arg, lets),
            _ => panic!("lint-model: unknown operator {op}"),
        }
    }

    fn lookup(&mut self, arg: &Value, lets: &[String]) -> String {
        let site = self.next_site;
        self.next_site += 1;
        let key = self.opt_expr(arg.get("key"), lets);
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
        let indexed = arg.get("key").is_none_or(item_only);
        format!(
            "e.generated_lookup(GeneratedLookup {{ site: {site}, indexed: {indexed}, over: {over:?}, types: &[{types}], key: {key}, value: {value}, from: {from}, field: {field:?}, before: {}, after: {}, all: {} }})",
            arg["before"] == true,
            arg["after"] == true,
            arg["all"] == true
        )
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
            if name == "v" || name == "run" || name == "lookup" || name == "match" {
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
