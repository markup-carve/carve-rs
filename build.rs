//! Generates the typed AST and the rule tables from the specification data in
//! `spec-data/` (a verbatim copy of `spec/0.2/data/` of the carve repository).
//! Nothing in `src/` copies a value from those files by hand.

#![allow(clippy::similar_names)]

use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

#[path = "build/clause_cases.rs"]
mod clause_cases;
#[path = "build/lint_codegen.rs"]
mod lint_codegen;
#[path = "build/slot_codegen.rs"]
mod slot_codegen;
#[path = "build/writer.rs"]
mod writer;

/// The repository's own tests reach the engine modules (`engine_modules!` in
/// src/lib.rs). The published package holds no `tests/`, so a downstream build
/// sees only the public API; `CARVE_PUBLIC_ONLY` builds that view in a checkout.
fn internals_cfg() {
    println!("cargo:rustc-check-cfg=cfg(carve_internal)");
    println!("cargo:rerun-if-env-changed=CARVE_PUBLIC_ONLY");
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    if !manifest.join("tests").is_dir() {
        return;
    }
    merge_clause_cases(&manifest.join("spec-conformance"));
    if std::env::var_os("CARVE_PUBLIC_ONLY").is_none() {
        println!("cargo:rustc-cfg=carve_internal");
    }
}

/// The clause cases as one file for `include_str!` in the tests.
fn merge_clause_cases(conformance: &Path) {
    let source = clause_cases::source(conformance)
        .unwrap_or_else(|| panic!("{}: no clause cases", conformance.display()));
    println!("cargo:rerun-if-changed={}", source.display());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default());
    write(
        &out.join("clause_cases.json"),
        &clause_cases::merged(&source),
    );
}

fn main() {
    let dir =
        PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default()).join("spec-data");
    println!("cargo:rerun-if-changed=spec-data");
    println!("cargo:rerun-if-changed=spec-conformance/writer-escape-tables.json");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=build/lint_codegen.rs");
    println!("cargo:rerun-if-changed=build/slot_codegen.rs");
    println!("cargo:rerun-if-changed=build/writer.rs");
    println!("cargo:rerun-if-changed=build/writer_positions.rs");
    for file in [
        "build/names.rs",
        "build/api_enums.rs",
        "build/ast_fields.rs",
        "build/ast_generated.rs",
        "build/ast_slots.rs",
        "build/clause_cases.rs",
    ] {
        println!("cargo:rerun-if-changed={file}");
    }
    println!("cargo:rerun-if-changed=src/lint/data_runtime.rs");
    internals_cfg();
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default());
    let [arena, owned, conv, view] = ast_codegen::gen_ast(
        &load(&dir, "ast-schema.json"),
        &load(&dir, "node-slots.json"),
    );
    write(&out.join("ast_gen.rs"), &arena);
    write(&out.join("ast_owned_gen.rs"), &owned);
    write(&out.join("ast_conv_gen.rs"), &conv);
    write(&out.join("ast_view_gen.rs"), &view);
    let engine = load(&dir.join("../build"), "lint-model-engine.json");
    let catalog = lint_catalog(&dir, &engine);
    write(&out.join("tables_gen.rs"), &gen_tables(&dir, &catalog));
    let [writer, pairs] = writer::generate(&dir);
    write(&out.join("writer_gen.rs"), &writer);
    write(&out.join("writer_pairs_gen.rs"), &pairs);
    write(&out.join("package_info_gen.rs"), &gen_package_info(&dir));
    write(
        &out.join("node_type_gen.rs"),
        &gen_node_types(&load(&dir, "ast-schema.json")),
    );
    write(
        &out.join("standard_extension_gen.rs"),
        &gen_standard_extensions(&load(&dir, "extensions.json")),
    );
    // The lint data as Rust constants, so a `carve lint` call parses no catalog or rule it does not reach (carve#6487).
    write(&out.join("lint-rules.json"), &catalog.to_string());
    write(
        &out.join("lint_catalog_gen.rs"),
        &gen_lint_catalog(&catalog),
    );
    let model = lint_model(&dir, &engine);
    write(&out.join("lint_model_gen.rs"), &gen_lint_model(&model));
    write(
        &out.join("lint_rules_gen.rs"),
        &lint_codegen::generate(&model),
    );
}

/// The pinned catalog with the `catalog` rows of `build/lint-model-engine.json`: rules of the spec newer than the pin.
fn lint_catalog(dir: &Path, engine: &Value) -> Value {
    let mut catalog = load(dir, "lint-rules.json");
    let Some(rules) = catalog["rules"].as_array_mut() else {
        return catalog;
    };
    for row in arr(engine, "catalog") {
        let id = s(row, "id");
        // `MESSAGES` is searched by id, so the row goes to its place in the sorted list.
        let at = rules.partition_point(|pinned| s(pinned, "id") < id);
        assert!(
            rules.get(at).is_none_or(|pinned| s(pinned, "id") != id),
            "the pin already states {id}: drop its engine rows"
        );
        rules.insert(at, row.clone());
    }
    catalog
}

/// The pinned lint model with the rows of `build/lint-model-engine.json`: engine rows for catalog rules the spec
/// leaves to engine code, and the rows of a spec ruling newer than the pin, which take the place of the pinned ones.
fn lint_model(dir: &Path, engine: &Value) -> Value {
    println!("cargo:rerun-if-changed=build/lint-model-engine.json");
    let mut model = load(dir, "lint-model.json");
    let Some(rules) = model["rules"].as_array_mut() else {
        return model;
    };
    let mut newer: BTreeMap<&str, Vec<&Value>> = BTreeMap::new();
    for row in arr(engine, "rules") {
        newer.entry(s(row, "id")).or_default().push(row);
    }
    for (id, rows) in newer {
        let mut pinned: Vec<&mut Value> = rules.iter_mut().filter(|r| r["id"] == id).collect();
        if pinned.is_empty() {
            rules.extend(rows.into_iter().cloned());
            continue;
        }
        assert_eq!(pinned.len(), rows.len(), "the pin has other rows for {id}");
        assert!(
            pinned.iter().zip(&rows).any(|(pin, row)| **pin != **row),
            "the pin already states {id}: drop its engine rows"
        );
        for (pin, row) in pinned.iter_mut().zip(rows) {
            **pin = row.clone();
        }
    }
    rules.iter_mut().for_each(lint_codegen::rule_whitespace);
    model
}

/// What lint's rule switch reads of each catalog row, so a lint call parses no catalog (carve#6487).
fn gen_lint_catalog(catalog: &Value) -> String {
    let mut out = String::from(
        "/// (id, usable, default) of each row of `lint-rules.json`, in order.\n\
         pub(super) const ROWS: &[(&str, bool, &str)] = &[\n",
    );
    for row in catalog["rules"].as_array().into_iter().flatten() {
        let Some(id) = row["id"].as_str() else {
            continue;
        };
        let usable = (row["channel"] == "lint" || row["channel"].is_null())
            && !matches!(row["status"].as_str(), Some("obsolete" | "void"));
        let default = row["default"].as_str().unwrap_or("on");
        let _ = writeln!(out, "    ({id:?}, {usable}, {default:?}),");
    }
    out.push_str("];\n");
    out
}

/// Rule selection metadata comes from the same model as the generated rule functions.
fn gen_lint_model(model: &Value) -> String {
    let names = |value: &Value| -> Vec<String> {
        value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|name| format!("{name:?}"))
            .collect()
    };
    let mut out = String::from(
        "pub(super) type RuleRow = (&'static str, Option<&'static str>, Option<&'static [&'static str]>, &'static [&'static str]);\n\n\
         pub(super) const RULES: &[RuleRow] = &[\n",
    );
    let mut text_rules = 0;
    let mut text_bracket = true;
    for rule in model["rules"].as_array().into_iter().flatten() {
        let types = rule.get("types").map_or_else(
            || "None".to_owned(),
            |types| format!("Some(&[{}])", names(types).join(", ")),
        );
        let over = rule["over"]
            .as_str()
            .map_or_else(|| "None".to_owned(), |over| format!("Some({over:?})"));
        if over == "Some(\"inline\")"
            && rule["types"]
                .as_array()
                .is_some_and(|types| types.iter().any(|kind| kind == "text"))
        {
            text_rules += 1;
            text_bracket &= rule["when"]["contains"].as_array().is_some_and(|args| {
                args.first().is_some_and(|first| first["f"] == "text")
                    && args.get(1).is_some_and(|second| second == "[")
            });
        }
        let _ = writeln!(
            out,
            "    ({:?}, {over}, {types}, &[{}]),",
            rule["id"].as_str().unwrap_or(""),
            names(&rule["verbatim"]).join(", ")
        );
    }
    let _ = writeln!(
        out,
        "];\npub(super) const VERBATIM_LEAVES: &[&str] = &[{}];\npub(super) const TEXT_NEEDS_BRACKET: bool = {};",
        names(&model["verbatim_leaves"]).join(", "),
        text_rules > 0 && text_bracket
    );
    out
}

#[path = "build/api_enums.rs"]
mod api_enums;
use api_enums::{gen_node_types, gen_package_info, gen_standard_extensions};

fn load(dir: &Path, name: &str) -> Value {
    let text = fs::read_to_string(dir.join(name)).unwrap_or_else(|e| panic!("read {name}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("parse {name}: {e}"))
}

fn write(path: &Path, text: &str) {
    fs::write(path, text).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
}

mod names {
    include!("build/names.rs");
}
use names::{camel, snake};

mod ast_codegen {
    use super::*;
    include!("build/ast_fields.rs");
    include!("build/ast_generated.rs");
    include!("build/ast_slots.rs");
}

// ---------------------------------------------------------------- tables

fn arr<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn s<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

fn code_point(text: &str) -> char {
    let hex = text.trim_start_matches("U+");
    u32::from_str_radix(hex, 16)
        .ok()
        .and_then(char::from_u32)
        .unwrap_or('\u{FFFD}')
}

fn gen_tables(dir: &Path, catalog: &Value) -> String {
    let mut out = String::from("// @generated by build.rs from spec-data/*.json.\n\n");
    gen_unicode(&mut out, &load(dir, "unicode-categories.json"));
    gen_limits(&mut out, &load(dir, "limits.json"));
    gen_tasks(&mut out, &load(dir, "task-states.json"));
    gen_divs(&mut out, &load(dir, "div-names.json"));
    gen_smart(&mut out, &load(dir, "smart-punctuation.json"));
    gen_quote_lookahead(&mut out, &load(dir, "smart-punctuation.json"));
    gen_slug(&mut out, &load(dir, "heading-slug.json"));
    gen_url(&mut out, &load(dir, "url-policy.json"));
    gen_options(&mut out, &load(dir, "options.json"));
    gen_delims(
        &mut out,
        &load(dir, "inline-delimiters.json"),
        &load(dir, "inline-braces.json"),
    );
    gen_includes(&mut out, &load(dir, "include-options.json"));
    gen_include_rules(&mut out, &load(dir, "includes.json"), catalog);
    gen_dispatch(&mut out, &load(dir, "line-shapes.json"));
    gen_ordered(&mut out, &load(dir, "ordered-styles.json"));
    gen_node_slots(&mut out, &load(dir, "node-slots.json"));
    gen_node_results(&mut out, &load(dir, "ast-results.json"));
    gen_writer_escape(
        &mut out,
        &load(
            &dir.join("../spec-conformance"),
            "writer-escape-tables.json",
        ),
    );
    out
}

/// Stage A of C2-W-088: resolve the parser-linked writer data at build time.
fn gen_writer_escape(out: &mut String, table: &Value) {
    let contexts = arr(table, "contexts");
    let kinds = arr(table, "opener_kinds");
    let kind = |name: &str| {
        kinds
            .iter()
            .find(|row| s(row, "name") == name)
            .unwrap_or_else(|| panic!("missing writer opener kind {name}"))
    };
    let mut inline = [0_u8; 128];
    let mut line = [0_u8; 128];
    for row in contexts {
        let block = s(row, "group") == "block";
        let after_space = arr(row, "positions")
            .iter()
            .any(|v| v.as_str() == Some("after_whitespace"));
        for trigger in arr(row, "triggers") {
            if let Some(first) = trigger
                .as_str()
                .and_then(|v| v.bytes().next())
                .filter(|&b| b < 128)
            {
                if block {
                    line[usize::from(first)] = 1;
                }
                if !block || after_space {
                    inline[usize::from(first)] = 1;
                }
            }
        }
    }
    // Block images and display math are parser line-first predicates even though
    // their escape contexts are not in the generic block group.
    for predicate in arr(kind("line_first"), "predicates") {
        if let Some(first) = s(predicate, "opener").bytes().next().filter(|&b| b < 128) {
            line[usize::from(first)] = 1;
        }
    }
    let mut sources = BTreeSet::new();
    for name in ["smart_dash", "smart_punctuation_run", "smart_quote"] {
        for predicate in arr(kind(name), "predicates") {
            let source = s(predicate, "opener");
            sources.insert(source.to_owned());
            if let Some(first) = source.bytes().next().filter(|&b| b < 128) {
                inline[usize::from(first)] = 1;
            }
        }
    }
    let mut marks = BTreeSet::new();
    for predicate in arr(kind("braced_opener"), "predicates") {
        let mark = s(predicate, "opener").strip_prefix('{').unwrap_or("");
        marks.insert(mark.to_owned());
        if let Some(first) = mark.bytes().next().filter(|&b| b < 128) {
            inline[usize::from(first)] = 1;
        }
    }
    inline[usize::from(b'}')] = 1;
    let ordered: String = arr(kind("ordered_delimiter"), "predicates")
        .iter()
        .map(|row| s(row, "opener"))
        .collect();
    let marks: String = marks.into_iter().collect();
    let _ = writeln!(
        out,
        "pub const WRITER_INLINE_TRIGGERS: &[u8; 128] = &{inline:?};"
    );
    let _ = writeln!(
        out,
        "pub const WRITER_LINE_TRIGGERS: &[u8; 128] = &{line:?};"
    );
    let _ = writeln!(
        out,
        "pub const WRITER_SMART_SOURCES: &[&str] = &{:?};",
        sources.into_iter().collect::<Vec<_>>()
    );
    let _ = writeln!(
        out,
        "pub const WRITER_BRACED_CLOSER_MARKS: &str = {marks:?};"
    );
    let _ = writeln!(
        out,
        "pub const WRITER_ORDERED_DELIMITERS: &str = {ordered:?};"
    );
    let _ = writeln!(
        out,
        "pub const WRITER_OPENER_KINDS: &str = {:?};",
        table["opener_kinds"].to_string()
    );
    let _ = writeln!(
        out,
        "pub const WRITER_REPAIR_CASES: &str = {:?};",
        table["repairs"].to_string()
    );
    let _ = writeln!(
        out,
        "pub const WRITER_REPAIR_FALLBACK: &str = {:?};",
        table["repair_fallback"].to_string()
    );
}

fn gen_node_results(out: &mut String, v: &Value) {
    out.push_str("/// A result field and its `when` condition.\npub type ResultField = (&'static str, Option<&'static str>);\n\n/// (node type, result fields)\npub const NODE_RESULTS: &[(&str, &[ResultField])] = &[\n");
    for (name, fields) in v
        .get("nodes")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let fields: Vec<String> = fields
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| {
                let field = f.get("field")?.as_str()?;
                let when = f.get("when").and_then(Value::as_str);
                Some(format!("({field:?}, {when:?})"))
            })
            .collect();
        let _ = writeln!(out, "    ({name:?}, &[{}]),", fields.join(", "));
    }
    out.push_str("];\n\n");
}

fn gen_node_slots(out: &mut String, v: &Value) {
    out.push_str("/// (node type, slot paths in walk order)\npub const NODE_SLOTS: &[(&str, &[&str])] = &[\n");
    for (name, slots) in v
        .get("nodes")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let paths: Vec<String> = slots
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|p| format!("{p:?}"))
            .collect();
        let _ = writeln!(out, "    ({name:?}, &[{}]),", paths.join(", "));
    }
    out.push_str("];\n\n");
}

fn gen_unicode(out: &mut String, v: &Value) {
    for category in arr(v, "categories") {
        let name = s(category, "name").to_ascii_uppercase();
        let _ = writeln!(out, "pub const UNICODE_{name}: &[(u32, u32)] = &[");
        for range in arr(category, "ranges") {
            let Some(range) = range.as_str() else {
                continue;
            };
            let (start, end) = range.split_once('-').unwrap_or((range, range));
            let start = u32::from_str_radix(start, 16).unwrap_or(0);
            let end = u32::from_str_radix(end, 16).unwrap_or(0);
            let _ = writeln!(out, "    (0x{start:x}, 0x{end:x}),");
        }
        out.push_str("];\n\n");
    }
}

fn gen_ordered(out: &mut String, v: &Value) {
    out.push_str("/// (ordered list style, HTML `type` value)\npub const ORDERED_STYLES: &[(&str, Option<&str>)] = &[\n");
    for row in arr(v, "styles") {
        let t = row.get("html_type").and_then(Value::as_str);
        let _ = writeln!(out, "    ({:?}, {t:?}),", s(row, "style"));
    }
    out.push_str("];\n\n");
}

fn gen_limits(out: &mut String, v: &Value) {
    for row in arr(v, "limits") {
        let name = s(row, "name").to_ascii_uppercase();
        let value = row.get("value").and_then(Value::as_u64).unwrap_or(0);
        let _ = writeln!(out, "pub const {name}: usize = {value};");
    }
    out.push('\n');
}

/// C2-N-024, C2-N-061: the failure causes in test order, the conflict rows,
/// and every catalog message.
fn gen_include_rules(out: &mut String, includes: &Value, rules: &Value) {
    out.push_str("/// (cause, code) in the order they are tested\npub const INCLUDE_CAUSES: &[(&str, &str)] = &[\n");
    for row in arr(includes, "causes") {
        let _ = writeln!(out, "    ({:?}, {:?}),", s(row, "name"), s(row, "code"));
    }
    out.push_str(
        "];\n\n/// (rule, options)\npub const INCLUDE_CONFLICTS: &[(&str, &[&str])] = &[\n",
    );
    for row in arr(includes, "conflicts") {
        let names: Vec<String> = arr(row, "options")
            .iter()
            .filter_map(Value::as_str)
            .map(|n| format!("{n:?}"))
            .collect();
        let _ = writeln!(out, "    ({:?}, &[{}]),", s(row, "rule"), names.join(", "));
    }
    out.push_str("];\n\n/// (code, channel, severity, messages)\npub const MESSAGES: &[(&str, &str, &str, &[&str])] = &[\n");
    for row in arr(rules, "rules") {
        let channel = row.get("channel").and_then(Value::as_str).unwrap_or("lint");
        let messages: Vec<String> = arr(row, "messages")
            .iter()
            .filter_map(|message| {
                message
                    .as_str()
                    .or_else(|| message.get("text").and_then(Value::as_str))
            })
            .map(|m| format!("{m:?}"))
            .collect();
        let _ = writeln!(
            out,
            "    ({:?}, {channel:?}, {:?}, &[{}]),",
            s(row, "id"),
            s(row, "severity"),
            messages.join(", ")
        );
    }
    out.push_str("];\n\n");
}

fn gen_tasks(out: &mut String, v: &Value) {
    out.push_str(concat!(
        "/// (box character, tree mark, `data-task-state` value, checked)\npub const TASK_STATES: ",
        "&[(char, char, Option<char>, bool)] = &[\n",
    ));
    for row in arr(v, "states") {
        let c = s(row, "char").chars().next().unwrap_or(' ');
        let m = s(row, "mark").chars().next().unwrap_or(' ');
        let attr = row
            .get("state_attribute")
            .and_then(Value::as_str)
            .and_then(|a| a.chars().next());
        let checked = row.get("checked").and_then(Value::as_bool).unwrap_or(false);
        let _ = writeln!(out, "    ({c:?}, {m:?}, {attr:?}, {checked}),");
    }
    out.push_str("];\n\n");
}

fn gen_divs(out: &mut String, v: &Value) {
    out.push_str("/// (div name, kind: `admonition`, `directive` or `figure_group`)\npub const DIV_NAMES: &[(&str, &str)] = &[\n");
    for row in arr(v, "names") {
        let _ = writeln!(out, "    ({:?}, {:?}),", s(row, "name"), s(row, "kind"));
    }
    out.push_str("];\n\n/// (sigil, container name, class)\npub const DIV_SIGILS: &[(char, &str, &str)] = &[\n");
    for row in arr(v, "sigils") {
        let c = s(row, "sigil").chars().next().unwrap_or(' ');
        let _ = writeln!(
            out,
            "    ({c:?}, {:?}, {:?}),",
            s(row, "name"),
            s(row, "class")
        );
    }
    out.push_str("];\n\n");
}

/// C2-I-104: `closes_before` of the quote rule.
fn gen_quote_lookahead(out: &mut String, v: &Value) {
    let rule = v
        .pointer("/quote_opens_after/closes_before")
        .expect("closes_before");
    for (name, field) in [
        ("QUOTE_READS_NEXT_CHARS", "after_chars"),
        ("QUOTE_CLOSES_BEFORE_CHARS", "chars"),
        ("QUOTE_CHARS_CLOSE_AFTER", "chars_apply_after"),
    ] {
        let chars: String = arr(rule, field).iter().filter_map(Value::as_str).collect();
        let _ = writeln!(out, "pub const {name}: &str = {chars:?};");
    }
}

fn gen_smart(out: &mut String, v: &Value) {
    out.push_str("/// (source run, replaced, kind, glyph)\npub const SMART_RUNS: &[(&str, bool, &str, &str)] = &[\n");
    for row in arr(v, "runs") {
        let replaced = row
            .get("replaced")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let _ = writeln!(
            out,
            "    ({:?}, {replaced}, {:?}, {:?}),",
            s(row, "source"),
            s(row, "kind"),
            s(row, "glyph")
        );
    }
    out.push_str(
        "];\n\n/// (kind, source, glyph)\npub const SMART_QUOTES: &[(&str, &str, &str)] = &[\n",
    );
    for row in arr(v, "quotes") {
        let _ = writeln!(
            out,
            "    ({:?}, {:?}, {:?}),",
            s(row, "kind"),
            s(row, "source"),
            s(row, "glyph")
        );
    }
    out.push_str(
        "];\n\n/// (kind, source, glyph)\npub const SMART_DASHES: &[(&str, &str, &str)] = &[\n",
    );
    for row in arr(v, "dashes") {
        let _ = writeln!(
            out,
            "    ({:?}, {:?}, {:?}),",
            s(row, "kind"),
            s(row, "source"),
            s(row, "glyph")
        );
    }
    out.push_str("];\n\n");
    let opens = v.get("quote_opens_after").cloned().unwrap_or(Value::Null);
    let chars: String = arr(&opens, "chars")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let _ = writeln!(out, "pub const QUOTE_OPENS_AFTER_CHARS: &str = {chars:?};");
    let closes = v
        .get("quote_closes_after_hyphen_dash_or_slash_before")
        .cloned()
        .unwrap_or(Value::Null);
    let chars: String = arr(&closes, "chars")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let _ = writeln!(
        out,
        "pub const QUOTE_CLOSES_AFTER_DASH_BEFORE_CHARS: &str = {chars:?};"
    );
    let words = v.get("apostrophe_words").cloned().unwrap_or(Value::Null);
    let list: Vec<String> = arr(&words, "words")
        .iter()
        .filter_map(Value::as_str)
        .map(|w| format!("{w:?}"))
        .collect();
    let _ = writeln!(
        out,
        "pub const APOSTROPHE_WORDS: &[&str] = &[{}];\n",
        list.join(", ")
    );
}

fn gen_slug(out: &mut String, v: &Value) {
    let removed: Vec<String> = arr(v, "removed")
        .iter()
        .map(|r| format!("{:?}", code_point(s(r, "code_point"))))
        .collect();
    let _ = writeln!(
        out,
        "pub const SLUG_REMOVED: &[char] = &[{}];",
        removed.join(", ")
    );
    out.push_str("pub const SLUG_REVERSED: &[(char, &str)] = &[\n");
    for row in arr(v, "reversed") {
        let g = s(row, "glyph").chars().next().unwrap_or(' ');
        let _ = writeln!(out, "    ({g:?}, {:?}),", s(row, "ascii"));
    }
    out.push_str("];\n\n");
    out.push_str("pub const SLUG_FOLDS: &[(char, &str)] = &[\n");
    for row in arr(&v["transliteration"], "folds") {
        let letter = s(row, "letter").chars().next().unwrap_or(' ');
        let _ = writeln!(out, "    ({letter:?}, {:?}),", s(row, "ascii"));
    }
    out.push_str("];\n\n");
}

fn gen_url(out: &mut String, v: &Value) {
    out.push_str("/// Inclusive code point ranges the scheme probe removes (C2-H-159).\npub const PROBE_REMOVES: &[(char, char)] = &[\n");
    for row in arr(v, "probe_removes") {
        let _ = writeln!(
            out,
            "    ({:?}, {:?}),",
            code_point(s(row, "from")),
            code_point(s(row, "to"))
        );
    }
    out.push_str("];\n\n/// (name, `name` or `prefix`)\npub const DROPPED_ATTRIBUTES: &[(&str, &str)] = &[\n");
    for row in arr(v, "dropped_attributes") {
        let _ = writeln!(out, "    ({:?}, {:?}),", s(row, "name"), s(row, "match"));
    }
    out.push_str("];\n\n/// (attribute, splits at commas too)\npub const URL_LIST_ATTRIBUTES: &[(&str, bool)] = &[\n");
    for row in arr(v, "url_list_attributes") {
        let comma = arr(row, "separators")
            .iter()
            .any(|x| x.as_str() == Some("comma"));
        let _ = writeln!(out, "    ({:?}, {comma}),", s(row, "name"));
    }
    out.push_str("];\n\n");
    let pats: Vec<String> = arr(v, "style_patterns")
        .iter()
        .map(|r| format!("{:?}", s(r, "text")))
        .collect();
    let _ = writeln!(
        out,
        "pub const STYLE_PATTERNS: &[&str] = &[{}];\n",
        pats.join(", ")
    );
    out.push_str(concat!(
        "pub struct ProfileRow {\n    pub name: &'static str,\n    pub denied_block: &'static ",
        "[&'static str],\n    pub denied_inline: &'static [&'static str],\n    pub allowed_block: ",
        "Option<&'static [&'static str]>,\n    pub allowed_inline: Option<&'static [&'static ",
        "str]>,\n    pub link_rel: &'static [&'static str],\n    pub max_nesting: Option<usize>,",
        "\n    pub max_length: Option<usize>,\n}\n\npub const PROFILES: &[ProfileRow] = &[\n",
    ));
    for row in arr(v, "profiles") {
        let list = |k: &str| {
            arr(row, k)
                .iter()
                .filter_map(Value::as_str)
                .map(|x| format!("{x:?}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let opt = |k: &str| {
            if row.get(k).is_some() {
                format!("Some(&[{}])", list(k))
            } else {
                "None".into()
            }
        };
        let num = |k: &str| {
            row.get(k)
                .and_then(Value::as_u64)
                .map_or("None".into(), |n| format!("Some({n})"))
        };
        let _ = writeln!(
            out,
            concat!(
                "    ProfileRow {{ name: {:?}, denied_block: &[{}], denied_inline: &[{}], allowed_block: ",
                "{}, allowed_inline: {}, link_rel: &[{}], max_nesting: {}, max_length: {} }},",
            ),
            s(row, "name"),
            list("denied_block"),
            list("denied_inline"),
            opt("allowed_block"),
            opt("allowed_inline"),
            list("link_rel"),
            num("max_nesting"),
            num("max_length")
        );
    }
    out.push_str("];\n\n");
}

fn gen_options(out: &mut String, v: &Value) {
    for row in arr(v, "options") {
        let name = s(row, "name");
        let default = row.get("default").cloned().unwrap_or(Value::Null);
        match name {
            "labels" => {
                out.push_str("pub const DEFAULT_LABELS: &[(&str, &str)] = &[\n");
                for (k, val) in default.as_object().into_iter().flatten() {
                    let _ = writeln!(out, "    ({k:?}, {:?}),", val.as_str().unwrap_or(""));
                }
                out.push_str("];\n");
            }
            "urlPolicy" => {
                let deny: Vec<String> = arr(&default, "deny")
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|x| format!("{x:?}"))
                    .collect();
                let _ = writeln!(
                    out,
                    "pub const DEFAULT_DENIED_SCHEMES: &[&str] = &[{}];",
                    deny.join(", ")
                );
            }
            _ => {
                if let Some(b) = default.as_bool() {
                    let _ = writeln!(
                        out,
                        "pub const DEFAULT_{}: bool = {b};",
                        snake(name).to_ascii_uppercase()
                    );
                } else if let Some(t) = default.as_str() {
                    let _ = writeln!(
                        out,
                        "pub const DEFAULT_{}: &str = {t:?};",
                        snake(name).to_ascii_uppercase()
                    );
                }
            }
        }
    }
    out.push('\n');
}

fn gen_delims(out: &mut String, v: &Value, braces: &Value) {
    out.push_str("/// (mark, node type, form `bare` or `braced`)\npub const DELIMITERS: &[(char, &str, &str)] = &[\n");
    for row in arr(v, "delimiters") {
        let c = s(row, "mark").chars().next().unwrap_or(' ');
        let _ = writeln!(
            out,
            "    ({c:?}, {:?}, {:?}),",
            s(row, "node"),
            s(row, "form")
        );
    }
    out.push_str("];\n");
    let marks: String = arr(braces, "order")
        .iter()
        .filter(|r| s(r, "name") == "braced_opener")
        .flat_map(|r| arr(r, "marks").iter().filter_map(Value::as_str))
        .collect();
    let _ = writeln!(out, "pub const BRACED_MARKS: &str = {marks:?};\n");
}

fn gen_includes(out: &mut String, v: &Value) {
    out.push_str(concat!(
        "/// (rank, key, value shape, needs value)\npub const ",
        "INCLUDE_OPTIONS: &[(u64, &str, &str, bool)] = &[\n",
    ));
    for row in arr(v, "options") {
        let rank = row.get("rank").and_then(Value::as_u64).unwrap_or(0);
        let _ = writeln!(
            out,
            "    ({rank}, {:?}, {:?}, {}),",
            s(row, "name"),
            s(row, "value"),
            row.get("needs_value")
                .and_then(Value::as_bool)
                .unwrap_or(false)
        );
    }
    out.push_str("];\n\n");
}

/// The dispatch of the block pass: for each ASCII character, the line shapes
/// that may start with it (`name` and `first` of line-shapes.json).
fn gen_dispatch(out: &mut String, v: &Value) {
    let mut table: Vec<Vec<String>> = vec![Vec::new(); 128];
    for shape in arr(v, "shapes") {
        let name = s(shape, "name");
        for first in arr(shape, "first").iter().filter_map(Value::as_str) {
            let b = first.as_bytes();
            let (lo, hi) = if b.len() == 3 && b[1] == b'-' {
                (b[0], b[2])
            } else {
                (b[0], b[0])
            };
            for c in lo..=hi {
                table[usize::from(c)].push(name.to_string());
            }
        }
    }
    out.push_str("/// Line shapes by first character (line-shapes.json `first`).\npub const SHAPES_BY_FIRST: [&[&str]; 128] = [\n");
    for row in &table {
        let names: Vec<String> = row.iter().map(|n| format!("{n:?}")).collect();
        let _ = writeln!(out, "    &[{}],", names.join(", "));
    }
    out.push_str("];\n");
}
