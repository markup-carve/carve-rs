use super::{
    JsonFacts, has_adjacent_plain_text, has_attribute_lines, json_estimate, pairs, spans, trim,
};
use serde_json::{Value, json};

fn trees() -> Vec<Value> {
    let text = include_str!(concat!(env!("OUT_DIR"), "/clause_cases.json"));
    let mut de = serde_json::Deserializer::from_str(text);
    de.disable_recursion_limit();
    let cases: Value = serde::Deserialize::deserialize(&mut de).unwrap_or_default();
    let mut out = vec![
        json!({"type": "document", "children": [{"type": "paragraph", "attrs":
                {"keyValues": [["k", "a\nb"]]}, "children": [{"type": "text", "value": "x *y "}]}]}),
        json!({"type": "table_cell", "colspan": 2, "children": []}),
        json!({"type": "paragraph", "children": [{"type": "text", "value": "a"},
                {"type": "text", "value": "b"}]}),
        json!({"type": "table_cell", "rowspan": "3", "data": {"type": "text", "value": "\t"}}),
    ];
    let opts = crate::api::ParseOptions::default();
    for case in cases
        .get("cases")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(input) = case.get("input").and_then(Value::as_str)
            && let Ok(tree) = crate::api::parse(input, &opts)
            && let Ok(value) = tree.value()
        {
            out.push(value);
        }
        if let Some(html) = case.pointer("/expected/html").and_then(Value::as_str)
            && let Ok(imported) = crate::import::import_html(html, false, true)
        {
            out.push(imported.tree.into_json());
        }
    }
    out
}

#[test]
fn one_walk_reads_what_each_check_reads() {
    let trees = trees();
    assert!(trees.len() > 1000, "{}", trees.len());
    for tree in &trees {
        let facts = JsonFacts::of(tree);
        assert_eq!(facts.attribute_lines, has_attribute_lines(tree), "{tree}");
        assert_eq!(
            facts.adjacent_plain_text,
            has_adjacent_plain_text(tree),
            "{tree}"
        );
        assert_eq!(facts.spaced_text, trim::has_spaced_text(tree), "{tree}");
        assert_eq!(facts.mark_text, pairs::json_has_mark_text(tree), "{tree}");
        assert_eq!(facts.counts, spans::json_has_counts(tree), "{tree}");
        assert_eq!(facts.estimate, json_estimate(tree), "{tree}");
        let caret = super::check::holds_caret_link(crate::view::V::Json(tree));
        assert!(facts.caret_link || !caret, "{tree}");
        assert_eq!(facts.span_marks, marked_cell(tree), "{tree}");
        let fields = |f: JsonFacts| {
            (
                f.attribute_lines,
                f.adjacent_plain_text,
                f.spaced_text,
                f.mark_text,
                f.counts,
                f.caret_link,
                f.span_marks,
                f.estimate,
            )
        };
        let imported = crate::shared_value::Value::from(tree.clone());
        let checked = JsonFacts::checked(&imported, usize::MAX, |_| (false, false));
        assert_eq!(checked.map(fields), Some(fields(facts)), "{tree}");
    }
}

fn marked_cell(v: &Value) -> bool {
    match v {
        Value::Array(items) => items.iter().any(marked_cell),
        Value::Object(m) => {
            (m.get("type") == Some(&json!("table_cell")) && m.contains_key("span"))
                || m.values().any(marked_cell)
        }
        _ => false,
    }
}

#[test]
fn the_checked_walk_refuses_past_the_nesting_limit() {
    let nested = |depth: usize| {
        let mut v = json!({"type": "text", "value": "x"});
        for _ in 0..depth {
            v = json!({"type": "block_quote", "children": [v]});
        }
        v
    };
    let quotes = |kind: &str| (kind == "block_quote", false);
    let imported = |depth| crate::shared_value::Value::from(nested(depth));
    assert!(JsonFacts::checked(&imported(3), 3, quotes).is_some());
    assert!(JsonFacts::checked(&imported(4), 3, quotes).is_none());
}
