//! C2-B-253: each pair of `equivalent.json` reads as the same tree once
//! `pos`, `segments` and `srcByteLength` are removed.

use carve::options::RenderOptions;
use serde_json::Value;

fn without_source_positions(v: &mut Value) {
    match v {
        Value::Object(m) => {
            m.remove("pos");
            m.remove("segments");
            m.remove("srcByteLength");
            m.values_mut().for_each(without_source_positions);
        }
        Value::Array(a) => a.iter_mut().for_each(without_source_positions),
        _ => {}
    }
}

fn tree(input: &str) -> Value {
    let mut v: Value = serde_json::from_str(&carve::tree_json(input, &RenderOptions::default()))
        .unwrap_or(Value::Null);
    without_source_positions(&mut v);
    v
}

#[test]
fn c2_b_253_equivalent_pairs_read_as_one_tree() {
    let path = format!(
        "{}/spec-conformance/equivalent.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let corpus: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap_or_default())
        .unwrap_or(Value::Null);
    let cases = corpus["cases"].as_array().cloned().unwrap_or_default();
    assert!(!cases.is_empty(), "no equivalent cases loaded");
    let mut failed = Vec::new();
    for c in &cases {
        if c["options"].as_object().is_some_and(|o| !o.is_empty()) {
            continue;
        }
        let input = c["input"].as_str().unwrap_or("");
        let plus_free = c["equivalentInput"].as_str().unwrap_or("");
        if tree(input) != tree(plus_free) {
            failed.push(c["id"].as_str().unwrap_or("?").to_string());
        }
    }
    assert!(
        failed.is_empty(),
        "{} of {} pairs differ: {failed:?}",
        failed.len(),
        cases.len()
    );
}

/// C2-W-162: the `plus-attach` fixes of an input that attaches give exactly its plus-free form.
#[test]
fn c2_w_162_fixes_write_the_plus_free_form() {
    let path = format!(
        "{}/spec-conformance/equivalent.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let corpus: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap_or_default())
        .unwrap_or(Value::Null);
    let mut failed = Vec::new();
    let mut checked = 0;
    for c in corpus["cases"].as_array().into_iter().flatten() {
        let attaches = c["clauses"]
            .as_array()
            .is_some_and(|clauses| clauses.iter().any(|id| id == "C2-B-252"));
        if !attaches {
            continue;
        }
        checked += 1;
        let mut text = c["input"].as_str().unwrap_or("").to_string();
        let mut fixes = carve::lint::plus_fixes(&text);
        fixes.sort_by_key(|fix| std::cmp::Reverse(fix.0));
        for (start, end, replacement) in fixes {
            text.replace_range(start..end, &replacement);
        }
        if text != c["equivalentInput"].as_str().unwrap_or("") {
            failed.push(c["id"].as_str().unwrap_or("?").to_string());
        }
    }
    assert!(checked > 0, "no attaching cases");
    assert!(
        failed.is_empty(),
        "fixes differ from the plus-free form: {failed:?}"
    );
}

#[test]
fn c2_w_162_fix_offsets_count_in_the_authored_source() {
    let source = "\0\n\n- a\n+\ntext\n";
    let fixes = carve::lint::plus_fixes(source);
    assert_eq!(fixes.len(), 1);
    let (start, end, text) = &fixes[0];
    assert_eq!(&source[*start..*end], "+\ntext\n");
    assert_eq!(text, "\n  text\n");
}

/// C2-B-253: code text holds no plus that could take effect; a list item beside it does.
#[test]
fn c2_w_162_fix_escapes_a_plus_only_behind_an_item_marker() {
    for (source, expected) in [
        (
            "> a\n+\n```\n- +\nb\n```\n",
            ">\n> ```\n> - +\n> b\n> ```\n",
        ),
        (
            "> a\n+\n%%%\n- +\nb\n%%%\n",
            ">\n> %%%\n> - +\n> b\n> %%%\n",
        ),
        (
            "> a\n+\n::: note\n```\n- +\nb\n```\n- +\nc\n:::\n",
            ">\n> ::: note\n> ```\n> - +\n> b\n> ```\n> - \\+\n> c\n> :::\n",
        ),
        ("> a\n+\n- +\n{.x}\nb\n", ">\n> - +\n> {.x}\n> b\n"),
        (
            "> a\n+\n::: note\n- +\nb\n:::\n",
            ">\n> ::: note\n> - \\+\n> b\n> :::\n",
        ),
        ("> - +\n[ ] x\n", "> - [ ] x\n"),
        ("> - +\n[ ] +\nb\n", "> - [ ] \\+\n>   b\n"),
        ("> - +\n[ ] - +\nb\n", "> - [ ] - \\+\n>   b\n"),
    ] {
        let fixes = carve::lint::plus_fixes(source);
        let texts: Vec<&str> = fixes.iter().map(|(_, _, text)| text.as_str()).collect();
        assert_eq!(texts, [expected], "{source}");
    }
}

/// C2-B-046, C2-B-245: a marker-line plus reads as the merged line, so a box that starts
/// the target's first line stands behind the marker, before a shortcut (C2-I-125).
#[test]
fn c2_b_245_a_task_box_below_a_marker_line_plus() {
    for (source, merged) in [
        ("- +\n[ ] x\n", "- [ ] x\n"),
        ("> - +\n[ ] x\n", "> - [ ] x\n"),
        ("1. +\n[x] x\ny\n", "1. [x] x\n   y\n"),
        ("- +\n[x] x\n\n[x]: /u\n", "- [x] x\n\n[x]: /u\n"),
        ("- [ ] +\n[x] x\n", "- [ ] [x] x\n"),
        ("-  +\n[ ] x\n", "-  [ ] x\n"),
    ] {
        assert_eq!(tree(source), tree(merged), "{source}");
    }
    let html = carve::api::render("- +\n[ ] x\n", &carve::api::RenderOptions::default());
    assert!(html.is_ok_and(|html| html.contains("type=\"checkbox\"")));
}

/// C2-B-251, C2-B-253: reading a region behind the host prefix gives the tree of
/// the source with that prefix written out, over hosts, plus forms, targets and
/// the lines that follow them.
#[test]
fn c2_b_253_generated_variants_read_as_their_plus_free_form() {
    let hosts = [
        "- a\n+\n",
        "10. a\n+\n",
        "- [ ] a\n+\n",
        "> a\n+\n",
        "> - a\n+\n",
        "- > a\n+\n",
        "- outer\n  - inner\n+\n",
        "[^n]: note\n\n      > Quote\n+\n",
        "- a\n  b\n+\n",
        "- a\n+   \n",
        "- +\n",
        "1. +\n",
        "- [ ] +\n",
        "> - +\n",
        "- - +\n",
        "-  +\n",
        "-{.x} +\n",
        "A.  +\n",
    ];
    let targets = [
        "text",
        "[ ] text",
        "[x] - d\nlazy",
        "[/] ```\n[ ] x\n```",
        "[ ]",
        "[?] ",
        "[a] text",
        "```\nx\n```",
        "> q",
        "- d",
        "* d",
        "| a |\n| b |",
        "{.x}\ntext",
        "%% c\ntext",
        "::: note\nx\n\ny\n:::",
        "***",
        "![i](a.png)\n^ cap",
        "== H",
        "+",
        "  indented",
        "",
        "```\nx",
        "```\n- +\nb\n```",
        "~~~ html\n> 1. +\nb\n~~~",
        "%%%\n- +\nb\n%%%",
        "::: note\n```\n- +\nb\n```\n- +\nc\n:::",
        "- ```\n  - +\n  b\n  ```",
        "> - +\nb",
        "- +\n- +\nb",
        "> ::: |\n> q\nlazy\n : i",
        "> ::: |\n> q\n> %%%\n- +\n> %%%",
        ":: x\n: ::: |\n  q\n %% c\n b",
    ];
    let followers = [
        "",
        "\n- b",
        "\nafter",
        "\n\nafter",
        "\n* c",
        "\n> z",
        "\n  more",
        "\n```\ny\n```",
    ];
    let mut failed = Vec::new();
    let mut checked = 0;
    for host in hosts {
        for target in targets {
            for follower in followers {
                let input = format!("{host}{target}{follower}\n");
                let mut plus_free = input.clone();
                let mut fixes = carve::lint::plus_fixes(&input);
                fixes.sort_by_key(|fix| std::cmp::Reverse(fix.0));
                for (start, end, replacement) in fixes {
                    plus_free.replace_range(start..end, &replacement);
                }
                checked += 1;
                if tree(&input) != tree(&plus_free) {
                    failed.push(input);
                }
            }
        }
    }
    assert!(checked > 1500, "{checked} variants");
    assert!(
        failed.is_empty(),
        "{} of {checked} variants differ: {failed:#?}",
        failed.len()
    );
}

/// Shapes from the frozen sweep corpus whose marker-line plus sits in a quote.
#[test]
fn c2_b_244_marker_line_plus_in_a_quote() {
    for input in [
        "> - +\n> - +\n> q\n",
        "> - +\n> - +\n\n> q\n",
        "- [x] +\n> quote\n- \n",
        "> - +\n> {.x}\n> q\n",
        "- - +\n> b\n",
    ] {
        let mut plus_free = input.to_string();
        let mut fixes = carve::lint::plus_fixes(input);
        fixes.sort_by_key(|fix| std::cmp::Reverse(fix.0));
        for (start, end, replacement) in fixes {
            plus_free.replace_range(start..end, &replacement);
        }
        assert_eq!(tree(input), tree(&plus_free), "{input:?} -> {plus_free:?}");
    }
}
