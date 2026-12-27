//! The assertion vocabulary used by the contract schema.

use super::{TreeError, TreeErrorReason, schema};
use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

const MISSING_FIELD: &str = "required field is missing";
const FIELD_COUNT: &str = "object field count is outside the schema";
const ARRAY_LENGTH: &str = "array length is outside the schema";
const MISSING_SLOT: &str = "required extension slot is missing";

/// The reason code of a schema failure, from the place it names (C2-T-080):
/// the root type, the version, an unknown field, a node type out of place, a
/// field of an extension or the envelope; any other failure is `invalid-value`.
pub(super) fn reason_at(path: &str, message: &str) -> TreeErrorReason {
    if path == "/type"
        || path == "/children"
        || path == "/astVersion" && message.contains("missing")
        || path.is_empty() && message.contains("root")
    {
        TreeErrorReason::NotATree
    } else if path == "/astVersion" {
        TreeErrorReason::UnsupportedVersion
    } else if message.starts_with("unknown") && message.ends_with("field") {
        TreeErrorReason::UnknownField
    } else if message.starts_with("unknown") && message.ends_with("node type") {
        TreeErrorReason::UnknownNodeType
    } else {
        reason_by_place(path, message)
    }
}

/// An extension or envelope field, a node type out of place, or any other value.
fn reason_by_place(path: &str, message: &str) -> TreeErrorReason {
    let last = path.rsplit('/').next().unwrap_or("");
    if path.starts_with("/extensions")
        || path.contains("/slots/")
        || path.contains("/props")
        || message == MISSING_SLOT
        || last == "slots" && message == FIELD_COUNT
        || matches!(last, "payload" | "resourceIds") && message == ARRAY_LENGTH
    {
        TreeErrorReason::InvalidExtension
    } else if path.starts_with("/vocabulary") {
        TreeErrorReason::InvalidEnvelope
    } else if last == "type" && message == "constant differs" {
        TreeErrorReason::MisplacedNode
    } else {
        TreeErrorReason::InvalidValue
    }
}

/// The compiled schema patterns, kept across calls: compiling them cost
/// several milliseconds per decode, and the extension host decodes per node.
fn compiled() -> &'static Mutex<HashMap<String, Regex>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Regex>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(super) fn validate(value: &Value, root: &Value) -> Result<(), TreeError> {
    let mut regexes = compiled().lock().map(|m| m.clone()).unwrap_or_default();
    let known = regexes.len();
    let result =
        check(value, root, root, "", &mut regexes).map_err(|(path, reason)| schema(&path, reason));
    if regexes.len() > known
        && let Ok(mut cache) = compiled().lock()
    {
        cache.extend(regexes);
    }
    result
}

type Failure = (String, &'static str);

fn fail(path: &str, reason: &'static str) -> Failure {
    (path.to_string(), reason)
}

fn check(
    value: &Value,
    rule: &Value,
    root: &Value,
    path: &str,
    regexes: &mut HashMap<String, Regex>,
) -> Result<(), Failure> {
    #[cfg(test)]
    CHECK_VISITS.with(|count| count.set(count.get() + 1));
    let rule = resolve(value, rule, root, path)?;
    check_base(value, rule, path)?;
    check_combinators(value, rule, root, path, regexes)?;
    check_content(value, rule, root, path, regexes)
}

/// The rule that decides: a reference and a rule that only names alternatives take no level of the stack.
fn resolve<'a>(
    value: &Value,
    mut rule: &'a Value,
    root: &'a Value,
    path: &str,
) -> Result<&'a Value, Failure> {
    loop {
        if let Some(reference) = rule["$ref"].as_str() {
            let Some(target) = reference.strip_prefix('#').filter(|t| t.starts_with('/')) else {
                return Err(fail(path, "external schema reference"));
            };
            rule = root
                .pointer(target)
                .ok_or_else(|| fail(path, "missing schema reference"))?;
        } else if let Some(branch) = sole_alternative(value, rule) {
            rule = branch;
        } else {
            return Ok(rule);
        }
    }
}

fn sole_alternative<'a>(value: &Value, rule: &'a Value) -> Option<&'a Value> {
    let rule = rule.as_object().filter(|rule| rule.len() == 1)?;
    let branches = rule.get("anyOf").or_else(|| rule.get("oneOf"))?.as_array()?;
    alternative(value, branches)
}

/// The branch the type or a constant of the value names.
fn alternative<'a>(value: &Value, branches: &'a [Value]) -> Option<&'a Value> {
    value["type"]
        .as_str()
        .and_then(|kind| typed_branch(branches, kind))
        .or_else(|| constant_branch(branches, value))
}

fn check_base(value: &Value, rule: &Value, path: &str) -> Result<(), Failure> {
    if let Some(expected) = rule["const"].as_str() {
        if value.as_str() != Some(expected) {
            return Err(fail(path, "constant differs"));
        }
    } else if rule.get("const").is_some() && value != &rule["const"] {
        return Err(fail(path, "constant differs"));
    }
    if rule["enum"]
        .as_array()
        .is_some_and(|items| !items.contains(value))
    {
        return Err(fail(path, "value is not in the enum"));
    }
    check_type(value, rule, path)
}

fn check_type(value: &Value, rule: &Value, path: &str) -> Result<(), Failure> {
    let Some(expected) = rule["type"].as_str() else {
        return Ok(());
    };
    let matches = match expected {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "integer" => value.as_i64().is_some() || value.as_u64().is_some(),
        "number" => value.is_number(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        _ => false,
    };
    if matches {
        Ok(())
    } else {
        Err(fail(path, "wrong value type"))
    }
}

fn check_content(
    value: &Value,
    rule: &Value,
    root: &Value,
    path: &str,
    regexes: &mut HashMap<String, Regex>,
) -> Result<(), Failure> {
    if let Some(s) = value.as_str() {
        check_string(s, rule, path, regexes)?;
    }
    if let Some(n) = value.as_f64() {
        check_number(n, rule, path)?;
    }
    if let Some(items) = value.as_array() {
        check_array(items, rule, root, path, regexes)?;
    }
    if let Some(object) = value.as_object() {
        check_object(object, rule, root, path, regexes)?;
    }
    Ok(())
}

fn check_combinators(
    value: &Value,
    rule: &Value,
    root: &Value,
    path: &str,
    regexes: &mut HashMap<String, Regex>,
) -> Result<(), Failure> {
    for name in ["allOf", "anyOf", "oneOf"] {
        let Some(branches) = rule[name].as_array() else {
            continue;
        };
        check_alternative(value, branches, name, root, path, regexes)?;
    }
    check_conditionals(value, rule, root, path, regexes)
}

fn check_alternative(
    value: &Value,
    branches: &[Value],
    name: &str,
    root: &Value,
    path: &str,
    regexes: &mut HashMap<String, Regex>,
) -> Result<(), Failure> {
    if name != "allOf"
        && let Some(branch) = alternative(value, branches)
    {
        return check(value, branch, root, path, regexes);
    }
    let (passed, failure) = matching_branches(value, branches, name, root, path, regexes);
    if name == "allOf" && passed != branches.len()
        || name == "anyOf" && passed == 0
        || name == "oneOf" && passed != 1
    {
        return Err(failure.unwrap_or_else(|| fail(path, "schema alternatives do not match")));
    }
    Ok(())
}

fn typed_branch<'a>(branches: &'a [Value], kind: &str) -> Option<&'a Value> {
    branches.iter().find(|branch| {
        branch["$ref"]
            .as_str()
            .is_some_and(|reference| reference.ends_with(&format!("/{kind}")))
    })
}

/// Select a schema alternative when every branch declares a constant for the
/// same field and the supplied value identifies exactly one of them.
fn constant_branch<'a>(branches: &'a [Value], value: &Value) -> Option<&'a Value> {
    let first = branches.first()?.get("properties")?.as_object()?;
    for key in first.keys() {
        let Some(supplied) = value.get(key) else {
            continue;
        };
        if !branches
            .iter()
            .all(|branch| branch_constant(branch, key).is_some())
        {
            continue;
        }
        let mut matches = branches
            .iter()
            .filter(|branch| branch_constant(branch, key) == Some(supplied));
        let selected = matches.next();
        if selected.is_some() && matches.next().is_none() {
            return selected;
        }
    }
    None
}

fn branch_constant<'a>(branch: &'a Value, key: &str) -> Option<&'a Value> {
    branch.get("properties")?.get(key)?.get("const")
}

fn matching_branches(
    value: &Value,
    branches: &[Value],
    name: &str,
    root: &Value,
    path: &str,
    regexes: &mut HashMap<String, Regex>,
) -> (usize, Option<Failure>) {
    let mut passed = 0;
    let mut failure = None;
    for branch in branches {
        match check(value, branch, root, path, regexes) {
            Ok(()) => {
                passed += 1;
                if name == "anyOf" || name == "oneOf" && passed > 1 {
                    break;
                }
            }
            Err(detail) if failure.is_none() => failure = Some(detail),
            Err(_) => {}
        }
    }
    (passed, failure)
}

fn check_conditionals(
    value: &Value,
    rule: &Value,
    root: &Value,
    path: &str,
    regexes: &mut HashMap<String, Regex>,
) -> Result<(), Failure> {
    if let Some(negated) = rule.get("not")
        && check(value, negated, root, path, regexes).is_ok()
    {
        return Err(fail(path, "forbidden value"));
    }
    if let Some(condition) = rule.get("if") {
        if check(value, condition, root, path, regexes).is_ok() {
            if let Some(consequence) = rule.get("then") {
                check(value, consequence, root, path, regexes)
                    .map_err(|failure| {
                        let empty = value["slots"].as_object().is_some_and(serde_json::Map::is_empty);
                        missing_slot(failure, path, empty)
                    })?;
            }
        } else if let Some(otherwise) = rule.get("else") {
            check(value, otherwise, root, path, regexes)?;
        }
    }
    Ok(())
}

/// C2-X-038, C2-X-046: a missing required slot is refused at its extension
/// node, and an empty `slots` at that field (C2-A-058).
fn missing_slot(failure: Failure, path: &str, empty_slots: bool) -> Failure {
    let place = failure.0.strip_prefix(path).unwrap_or("");
    let slot = place.strip_prefix("/slots").and_then(|rest| {
        rest.strip_prefix('/')
            .map_or(rest.is_empty().then_some(rest), Some)
    });
    if failure.1 != MISSING_FIELD || slot.is_none_or(|slot| slot.contains('/')) {
        return failure;
    }
    if empty_slots {
        return fail(&format!("{path}/slots"), FIELD_COUNT);
    }
    fail(path, MISSING_SLOT)
}

fn check_string(
    value: &str,
    rule: &Value,
    path: &str,
    regexes: &mut HashMap<String, Regex>,
) -> Result<(), Failure> {
    let chars = value.chars().count();
    if rule["minLength"]
        .as_u64()
        .is_some_and(|n| chars < usize::try_from(n).unwrap_or(usize::MAX))
        || rule["maxLength"]
            .as_u64()
            .is_some_and(|n| chars > usize::try_from(n).unwrap_or(usize::MAX))
    {
        return Err(fail(path, "string length is outside the schema"));
    }
    if let Some(pattern) = rule["pattern"].as_str() {
        if pattern.starts_with("^(?![iI]") {
            if value.eq_ignore_ascii_case("id") || value.eq_ignore_ascii_case("class") {
                return Err(fail(path, "attribute key is reserved"));
            }
            return pattern_match(value, "^[A-Za-z_][A-Za-z0-9_-]*$", path, regexes);
        }
        pattern_match(value, &without_lookahead(pattern), path, regexes)?;
    }
    Ok(())
}

/// C2-I-094: the extension name patterns use a lookahead the `regex` crate lacks.
fn without_lookahead(pattern: &str) -> std::borrow::Cow<'_, str> {
    const NAME: &str = "(?=[A-Za-z_])[A-Za-z0-9_-]*[A-Za-z0-9]";
    if pattern.contains(NAME) {
        pattern
            .replace(NAME, "(?:[A-Za-z]|[A-Za-z_][A-Za-z0-9_-]*[A-Za-z0-9])")
            .into()
    } else {
        pattern.into()
    }
}

fn pattern_match(
    value: &str,
    pattern: &str,
    path: &str,
    regexes: &mut HashMap<String, Regex>,
) -> Result<(), Failure> {
    if !regexes.contains_key(pattern) {
        let compiled = Regex::new(pattern).map_err(|_| fail(path, "schema pattern is invalid"))?;
        regexes.insert(pattern.to_string(), compiled);
    }
    if !regexes.get(pattern).is_some_and(|re| re.is_match(value)) {
        return Err(fail(path, "string does not match schema pattern"));
    }
    Ok(())
}

fn check_number(value: f64, rule: &Value, path: &str) -> Result<(), Failure> {
    if rule["minimum"].as_f64().is_some_and(|n| value < n)
        || rule["maximum"].as_f64().is_some_and(|n| value > n)
        || rule["exclusiveMinimum"]
            .as_f64()
            .is_some_and(|n| value <= n)
        || rule["exclusiveMaximum"]
            .as_f64()
            .is_some_and(|n| value >= n)
    {
        return Err(fail(path, "number is outside the schema"));
    }
    Ok(())
}

fn check_array(
    items: &[Value],
    rule: &Value,
    root: &Value,
    path: &str,
    regexes: &mut HashMap<String, Regex>,
) -> Result<(), Failure> {
    if rule["minItems"]
        .as_u64()
        .is_some_and(|n| items.len() < usize::try_from(n).unwrap_or(usize::MAX))
        || rule["maxItems"]
            .as_u64()
            .is_some_and(|n| items.len() > usize::try_from(n).unwrap_or(usize::MAX))
    {
        return Err(fail(path, ARRAY_LENGTH));
    }
    if rule["uniqueItems"] == true {
        for (i, item) in items.iter().enumerate() {
            if items.get(..i).is_some_and(|prefix| prefix.contains(item)) {
                return Err(fail(&format!("{path}/{i}"), "array item repeats"));
            }
        }
    }
    let prefixes = rule["prefixItems"].as_array();
    for (i, item) in items.iter().enumerate() {
        let item_rule = prefixes
            .and_then(|p| p.get(i))
            .or_else(|| rule.get("items"));
        match item_rule {
            Some(Value::Bool(false)) => {
                return Err(fail(&format!("{path}/{i}"), "extra array item"));
            }
            Some(item_rule) => check(item, item_rule, root, &format!("{path}/{i}"), regexes)?,
            None => {}
        }
    }
    if let Some(contains) = rule.get("contains") {
        let count = items
            .iter()
            .filter(|item| check(item, contains, root, path, regexes).is_ok())
            .count();
        if count < usize::try_from(rule["minContains"].as_u64().unwrap_or(1)).unwrap_or(usize::MAX)
            || rule["maxContains"]
                .as_u64()
                .is_some_and(|n| count > usize::try_from(n).unwrap_or(usize::MAX))
        {
            return Err(fail(path, "array contents do not match"));
        }
    }
    Ok(())
}

fn check_object(
    object: &serde_json::Map<String, Value>,
    rule: &Value,
    root: &Value,
    path: &str,
    regexes: &mut HashMap<String, Regex>,
) -> Result<(), Failure> {
    // A one-of over typed nodes must reject a wrong branch before descending
    // into its children. Otherwise every wrong branch recursively validates
    // the whole subtree before the `type` property is reached.
    if let (Some(actual), Some(expected)) = (
        object.get("type").and_then(Value::as_str),
        rule.get("properties")
            .and_then(|p| p.get("type"))
            .and_then(|t| t.get("const"))
            .and_then(Value::as_str),
    ) && actual != expected
    {
        return Err(fail(&format!("{path}/type"), "constant differs"));
    }
    if rule["minProperties"]
        .as_u64()
        .is_some_and(|n| object.len() < usize::try_from(n).unwrap_or(usize::MAX))
        || rule["maxProperties"]
            .as_u64()
            .is_some_and(|n| object.len() > usize::try_from(n).unwrap_or(usize::MAX))
    {
        return Err(fail(path, FIELD_COUNT));
    }
    for required in rule["required"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if !object.contains_key(required) {
            return Err(fail(
                &format!("{path}/{required}"),
                MISSING_FIELD,
            ));
        }
    }
    for (key, value) in object {
        check_property(key, value, rule, root, path, regexes)?;
    }
    check_dependent_required(object, rule, path)
}

#[cfg(test)]
thread_local! {
    static CHECK_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn check_property(
    key: &str,
    value: &Value,
    rule: &Value,
    root: &Value,
    path: &str,
    regexes: &mut HashMap<String, Regex>,
) -> Result<(), Failure> {
    let place = format!("{path}/{}", key.replace('~', "~0").replace('/', "~1"));
    if let Some(names) = rule.get("propertyNames") {
        check(
            &Value::String(key.to_string()),
            names,
            root,
            &place,
            regexes,
        )?;
    }
    if let Some(named) = rule["properties"].get(key) {
        return check(value, named, root, &place, regexes);
    }
    let mut patterned = false;
    if let Some(patterns) = rule["patternProperties"].as_object() {
        for (pattern, subrule) in patterns {
            if pattern_match(key, pattern, &place, regexes).is_ok() {
                check(value, subrule, root, &place, regexes)?;
                patterned = true;
            }
        }
    }
    if patterned {
        return Ok(());
    }
    match rule.get("additionalProperties") {
        Some(Value::Bool(false)) => Err(fail(&place, "unknown field")),
        Some(subrule) if subrule.is_object() => check(value, subrule, root, &place, regexes),
        _ => Ok(()),
    }
}

fn check_dependent_required(
    object: &serde_json::Map<String, Value>,
    rule: &Value,
    path: &str,
) -> Result<(), Failure> {
    if let Some(dependencies) = rule["dependentRequired"].as_object() {
        for (key, required) in dependencies {
            if !object.contains_key(key) {
                continue;
            }
            for name in required
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                if !object.contains_key(name) {
                    return Err(fail(
                        &format!("{path}/{name}"),
                        "dependent field is missing",
                    ));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod typed_branch_depth_test {
    use super::*;

    #[test]
    fn wrong_root_kind_does_not_rescan_nested_children() {
        let mut child = serde_json::json!({"type":"text", "value":"x"});
        for _ in 0..8 {
            child = serde_json::json!({"type":"superscript", "children":[child]});
        }
        let doc = serde_json::json!({"type":"document", "astVersion":"3.0", "children":[child]});
        let fallback = Value::Null;
        let definitions = super::super::definitions();
        assert!(definitions.is_ok());
        let schema = definitions.unwrap_or(&fallback);
        CHECK_VISITS.with(|count| count.set(0));
        let result = validate(&doc, schema);
        let visits = CHECK_VISITS.with(std::cell::Cell::get);
        assert!(result.is_err());
        assert!(
            visits < 1_000,
            "{visits} schema visits for one wrong root child"
        );
    }
}
