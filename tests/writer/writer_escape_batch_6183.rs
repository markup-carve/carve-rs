//! Escapes and braced forms beside a lost CR, a braced comment, a flattened wrapper and a pending text note.

use serde_json::{Value, json};

type Checked = Result<(), Box<dyn std::error::Error>>;

/// The written source and the `code path` of each diagnostic of one JSON API call.
fn written(request: &Value) -> Result<(String, Vec<String>), Box<dyn std::error::Error>> {
    let reply: Value = serde_json::from_str(&carve::api::json::call(&request.to_string()))?;
    let ok = reply.get("ok").ok_or_else(|| reply.to_string())?;
    let source = ok
        .get("source")
        .or_else(|| ok.get("output"))
        .and_then(Value::as_str)
        .ok_or("no source")?;
    let diagnostics = ok
        .get("diagnostics")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|d| {
                    let field = |name| d.get(name).and_then(Value::as_str).unwrap_or_default();
                    format!("{} {}", field("code"), field("path"))
                })
                .collect()
        })
        .unwrap_or_default();
    Ok((source.to_owned(), diagnostics))
}

fn format(source: &str) -> Result<(String, Vec<String>), Box<dyn std::error::Error>> {
    written(&json!({"call": "formatWithDiagnostics", "source": source}))
}

/// The tree of `source`, written without its source.
fn rewritten(source: &str) -> Result<(String, Vec<String>), Box<dyn std::error::Error>> {
    let parsed = carve::api::json::call(&json!({"call": "parse", "source": source}).to_string());
    let parsed: Value = serde_json::from_str(&parsed)?;
    let tree = parsed.pointer("/ok/tree").ok_or("no tree")?;
    written(&json!({"call": "writeWithDiagnostics", "tree": tree, "options": {}}))
}

fn paragraph(children: &Value) -> Result<(String, Vec<String>), Box<dyn std::error::Error>> {
    written(&json!({
        "call": "writeWithDiagnostics",
        "tree": {
            "type": "document",
            "astVersion": "3.0",
            "children": [{"type": "paragraph", "children": children}],
        },
        "options": {},
    }))
}

fn imported(html: &str) -> Result<String, Box<dyn std::error::Error>> {
    Ok(written(&json!({"call": "importDocument", "from": "html", "source": html}))?.0)
}

fn text(value: &str) -> Value {
    json!({"type": "text", "value": value})
}

const COMMENT: &str = r#"{"type":"comment","form":"braced","value":"x"}"#;

#[test]
fn an_en_dash_keeps_its_two_hyphens_before_a_lost_cr() -> Checked {
    let (source, diagnostics) = format("a--\\--b\r")?;
    assert_eq!(source, "a--\\-\\-b\r\n");
    assert_eq!(
        diagnostics,
        ["field-unspellable /children/0/children/2/value"]
    );
    Ok(())
}

#[test]
fn a_lost_cr_is_the_only_loss_of_a_repaired_heading() -> Checked {
    assert_eq!(
        format("= <\\---\r")?,
        (
            "= \\<\\---\r\n".to_owned(),
            vec!["field-unspellable /children/0/children/2/value".to_owned()]
        )
    );
    assert_eq!(rewritten("= \\<==\\=>\r")?.0, "= \\<\\=\\=\\=\\>\r\n");
    Ok(())
}

#[test]
fn a_candidate_before_a_lost_cr_keeps_the_loss_report() -> Checked {
    let (source, diagnostics) = format(">\\<---- \r")?;
    assert_eq!(source, ">\\<---- \r\n");
    assert_eq!(
        diagnostics,
        ["field-unspellable /children/0/children/3/value"]
    );
    Ok(())
}

#[test]
fn a_repaired_first_line_takes_no_blank_line_above_it() -> Checked {
    assert_eq!(format("--\\-")?.0, "--\\-\n");
    assert_eq!(rewritten("--\\-")?.0, "--\\-\n");
    Ok(())
}

#[test]
fn a_braced_comment_counts_as_nothing_beside_a_pair() -> Checked {
    let comment: Value = serde_json::from_str(COMMENT)?;
    let strong = json!({"type": "strong", "children": [text("b")]});
    let emphasis = json!({"type": "emphasis", "children": [text("b")]});
    let cases = [
        (json!([text("D"), comment, strong]), "D{% x %}{*b*}\n"),
        (json!([text("D"), comment, emphasis]), "D{% x %}{/b/}\n"),
        (json!([strong, comment, text("D")]), "{*b*}{% x %}D\n"),
        (
            json!([text("D"), comment, comment, strong]),
            "D{% x %}{% x %}{*b*}\n",
        ),
        // A space or the pair's own mark past the comment leaves the bare form.
        (json!([text("D "), comment, strong]), "D {% x %}*b*\n"),
        (json!([text("*"), comment, strong]), "*{% x %}*b*\n"),
    ];
    for (children, expected) in cases {
        assert_eq!(paragraph(&children)?, (expected.to_owned(), Vec::new()));
    }
    Ok(())
}

#[test]
fn a_lost_node_behind_the_pair_leaves_the_braces() -> Checked {
    let comment: Value = serde_json::from_str(COMMENT)?;
    let children = json!([
        text("D"),
        comment,
        {"type": "strong", "children": [text("b")]},
        text(" "),
        {"type": "small_caps", "children": [text("c")]},
    ]);
    assert_eq!(
        paragraph(&children)?,
        (
            "D{% x %}{*b*} c\n".to_owned(),
            vec!["structure-unspellable /children/0/children/4".to_owned()]
        )
    );
    Ok(())
}

#[test]
fn a_text_before_small_caps_pairs_like_two_texts() -> Checked {
    let children = json!([{"type": "strong", "children": [
        text("x*"),
        {"type": "small_caps", "children": [text("v")]},
    ]}]);
    assert_eq!(
        paragraph(&children)?,
        (
            "{*x*v*}\n".to_owned(),
            vec!["structure-unspellable /children/0/children/0/children/1".to_owned()]
        )
    );
    Ok(())
}

#[test]
fn a_mark_and_a_brace_apart_in_the_source_close_no_braced_pair() -> Checked {
    let citation = json!({"type": "citation_group", "raw": "x*", "children": []});
    let strike = json!({"type": "strike", "children": [text("} z")]});
    let ruby = json!({"type": "ruby", "pairs": [{
        "type": "ruby_pair",
        "base": [text("x")],
        "annotation": [text("y*")],
    }]});
    let strong = |children: Value| json!([{"type": "strong", "children": children}]);
    assert_eq!(
        paragraph(&strong(json!([citation, strike])))?.0,
        "{*x*{~} z~}*}\n"
    );
    assert_eq!(
        paragraph(&strong(json!([ruby, text("} z")])))?.0,
        "{*x(y*)} z*}\n"
    );
    // Glued to the brace, the raw mark would close the braced form, so the pair stays bare.
    assert_eq!(
        paragraph(&strong(json!([citation, text("} z")])))?.0,
        "*x*} z*\n"
    );
    Ok(())
}

#[test]
fn a_note_of_another_item_takes_its_own_backslash() -> Checked {
    let source = "- ^\\[a]\n- ^[*\\]*[^][]\n";
    assert_eq!(rewritten(source)?, (source.to_owned(), Vec::new()));
    Ok(())
}

#[test]
fn every_early_closer_of_a_pending_note_is_escaped_at_once() -> Checked {
    assert_eq!(
        format("^[%%(u)\\]`c`\\][^][]\\^")?.0,
        "^[%%(u)\\]`c`\\][^][]^\n"
    );
    assert_eq!(
        format("^[\\{\\]\\{`c`\\^\\][^][]")?.0,
        "^[{\\]{`c`^\\][^][]\n"
    );
    Ok(())
}

#[test]
fn a_brace_without_a_quoted_value_keeps_the_note_scan() -> Checked {
    assert_eq!(
        imported(r#"<p>^[a]<a href="u">^</a><em>{z}</em>]</p>"#)?,
        "^[a\\][^](u)/{z}/\\]\n"
    );
    assert_eq!(
        imported(r#"<p>^[a]<a href="u">^</a> {z}]</p>"#)?,
        "^[a\\][^](u) {z}\\]\n"
    );
    Ok(())
}

#[test]
fn a_bracket_in_a_bare_attribute_value_closes_no_note() -> Checked {
    let source = "^[a\\][^][] {x=]^[a]}\n";
    assert_eq!(rewritten(source)?, (source.to_owned(), Vec::new()));
    Ok(())
}

#[test]
fn a_brace_at_the_start_of_a_ruby_base_stands_behind_the_mark_before_it() -> Checked {
    let citation = |raw: &str| json!({"type": "citation_group", "raw": raw, "children": []});
    let ruby = json!({"type": "ruby", "pairs": [{
        "type": "ruby_pair",
        "base": [text("} z")],
        "annotation": [text("y")],
    }]});
    let strong = |children: Value| json!([{"type": "strong", "children": children}]);
    // Braces around the pair would end at the `*}` the citation and the base write.
    assert_eq!(
        paragraph(&strong(json!([text("x*"), citation("*"), ruby])))?.0,
        "*x**} z(y)*\n"
    );
    assert_eq!(
        paragraph(&strong(json!([citation("x*"), ruby])))?.0,
        "*x*} z(y)*\n"
    );
    let strike = json!({"type": "strike", "children": [citation("x*"), text("} z")]});
    assert_eq!(paragraph(&strong(json!([strike])))?.0, "*{~x*} z~}*\n");
    Ok(())
}

#[test]
fn a_tail_split_over_several_texts_reads_as_one_behind_a_sign() -> Checked {
    let sign = json!({
        "type": "smart_punctuation",
        "kind": "less_than_or_equal",
        "glyph": "\u{2264}",
        "source": "<=",
    });
    for tail in [vec!["=", "=", "=]"], vec!["=", "=", "=", "=", "]"]] {
        let mut children = vec![text("x { "), sign.clone()];
        // The `data` keeps the texts apart in the tree the writer reads.
        children.extend(
            tail.iter()
                .map(|value| json!({"type": "text", "value": value, "data": {}})),
        );
        let joined = tail.concat();
        let expected = format!("x {{ <=\\{joined}\n");
        assert_eq!(paragraph(&json!(children))?, (expected, Vec::new()));
    }
    Ok(())
}

#[test]
fn a_bracket_that_nothing_closes_bounds_no_pending_note() -> Checked {
    // The texts stay apart, and the `]` of the second one closes its own bracket.
    let apart = |value: &str| json!({"type": "text", "value": value, "data": {}});
    let link = json!({"type": "link", "href": "u", "children": [text("^")]});
    assert_eq!(
        paragraph(&json!([apart("^[a] [x "), apart("^[b]"), link]))?,
        ("^[a\\] [x ^[b\\][^](u)\n".to_owned(), Vec::new())
    );
    assert_eq!(
        imported(r#"<p>^[a] [x ^[b]<a href="u">^</a></p>"#)?,
        "^[a\\] [x ^[b\\][^](u)\n"
    );
    assert_eq!(
        imported(r#"<p>^[a] [x] [y ^[b]<a href="u">^</a></p>"#)?,
        "^[a\\] [x] [y ^[b\\][^](u)\n"
    );
    // A `]` in a pair behind the text closes the bracket, so the scan keeps it.
    assert_eq!(
        imported(r#"<p>^[a ] [x ^[b]<a href="u">^</a><em>z]</em></p>"#)?,
        "^[a \\] [x ^[b][^](u)/z]/\n"
    );
    Ok(())
}
