//! carve#8684, C2-W-081: a hard-break div with a name keeps it on its opener, so an extension claims the div again.

use serde_json::{Value, json};

type Checked = Result<(), Box<dyn std::error::Error>>;

const CLAIMED: &str = "{.hardbreaks}\n::: details\nterm\\\n: para\n:::\n";

fn call(request: &Value) -> Result<Value, Box<dyn std::error::Error>> {
    let mut reply: Value = serde_json::from_str(&carve::api::json::call(&request.to_string()))?;
    let ok = reply.get_mut("ok").map(Value::take);
    ok.ok_or_else(|| format!("{request}\n{reply}").into())
}

/// Checks the text of a reply and the codes of its diagnostics.
fn check(request: &Value, source: &str, codes: &[&str]) -> Checked {
    let ok = call(request)?;
    let written = ok.get("source").or_else(|| ok.get("output"));
    assert_eq!(written.and_then(Value::as_str), Some(source), "{request}");
    let diagnostics = ok.get("diagnostics").and_then(Value::as_array);
    let found: Vec<_> = diagnostics
        .into_iter()
        .flatten()
        .filter_map(|d| d.get("code")?.as_str())
        .collect();
    assert_eq!(found, codes, "{request}");
    Ok(())
}

fn formatted(source: &str, extensions: &[&str], expected: &str) -> Checked {
    let options = json!({"extensions": extensions});
    let request = json!({"call": "formatWithDiagnostics", "source": source, "options": options});
    check(&request, expected, &[])
}

fn written(classes: &[&str], content: &[Value], expected: &str) -> Checked {
    let paragraph = json!({"type": "paragraph", "children": content});
    let div = json!({"type": "div", "attrs": {"classes": classes}, "children": [paragraph]});
    let tree = json!({"type": "document", "astVersion": "3.0", "children": [div]});
    let request = json!({"call": "writeWithDiagnostics", "tree": tree, "options": {}});
    check(&request, expected, &[])
}

fn text(value: &str) -> Value {
    json!({"type": "text", "value": value})
}

/// CC-8905: `fmt` keeps both claims.
#[test]
fn a_claimed_div_in_a_claimed_div_keeps_its_name() -> Checked {
    let source = ":::: details\n{.hardbreaks}\n::: details\nterm\n: para\n:::\n::::\n";
    let expected = format!(":::: details\n{CLAIMED}::::\n");
    formatted(source, &["carve.details"], &expected)
}

/// CC-8814, CC-8906: the records of both divs.
#[test]
fn the_records_hold_the_class_form() -> Checked {
    for outer in ["details", "spoiler"] {
        let source =
            format!(":::: {outer}\n{{.hardbreaks}}\n::: details\nterm\n: para\n:::\n::::\n");
        let options = json!({"extensions": ["carve.details", "carve.spoilerBlock"]});
        let ok = call(&json!({"call": "parse", "source": source, "options": options}))?;
        let record = |path: &str| ok.pointer(path).and_then(Value::as_str);
        assert_eq!(record("/tree/children/0/source/body"), Some(CLAIMED));
        assert_eq!(
            record("/tree/children/0/slots/body/0/source/body"),
            Some("term\\\n: para\n")
        );
    }
    Ok(())
}

/// CC-405, CC-8907, CC-8908: the form of a supplied div follows from whether its classes name it.
#[test]
fn a_supplied_div_takes_the_opener_only_without_a_name() -> Checked {
    let content = [text("a"), json!({"type": "hard_break"}), text("b")];
    for (classes, expected) in [
        (&["hardbreaks"][..], "::: \\\na\nb\n:::\n"),
        (&["note", "hardbreaks"], "{.note}\n::: \\\na\nb\n:::\n"),
        (
            &["box", "hardbreaks"],
            "{.hardbreaks}\n::: box\na\\\nb\n:::\n",
        ),
        (
            &["box", "x", "hardbreaks"],
            "{.x .hardbreaks}\n::: box\na\\\nb\n:::\n",
        ),
    ] {
        written(classes, &content, expected)?;
    }
    Ok(())
}

/// C2-W-002: a line comment would take the backslash, and the class makes the bare line end a hard break.
#[test]
fn a_hard_break_behind_a_line_comment_is_a_bare_line_end() -> Checked {
    let comment = json!({"type": "comment", "form": "line", "value": "hi"});
    let content = [text("a"), comment, json!({"type": "hard_break"}), text("b")];
    written(
        &["box", "hardbreaks"],
        &content,
        "{.hardbreaks}\n::: box\na %% hi\nb\n:::\n",
    )?;
    written(
        &["box", "hardbreaks", "y"],
        &content,
        "{.hardbreaks .y}\n::: box\na %% hi\nb\n:::\n",
    )
}

/// CC-8909, CC-8910: a class that a matcher would claim is no name, so the authored opener stays.
#[test]
fn an_authored_opener_below_a_claimable_class_stays() -> Checked {
    let inner = "{.details}\n::: \\\nterm\n: para\n:::\n";
    let extensions = ["carve.spoilerBlock", "carve.details"];
    formatted(inner, &extensions, inner)?;
    let nested = format!(":::: spoiler\n{inner}::::\n");
    formatted(&nested, &extensions, &nested)
}

/// CC-8911, CC-8912, C2-X-023: a record is written where its body is canonical for the class of its div.
#[test]
fn a_record_is_compared_below_the_class_of_its_div() -> Checked {
    let options = json!({"extensions": ["carve.details", "carve.spoilerBlock"]});
    let write = |tree: &Value, extensions: &Value| json!({"call": "writeWithDiagnostics", "tree": tree, "options": extensions});
    for source in [
        CLAIMED.to_owned(),
        format!(":::: details\n{CLAIMED}::::\n"),
        ":::: spoiler\n{.details}\n::: \\\nterm\n: para\n:::\n::::\n".to_owned(),
        // The run is longer than the one of the code needs.
        "{.hardbreaks}\n:::: details \"t\"\na\\\nb\n\n```\n:::\n```\n::::\n".to_owned(),
    ] {
        let mut ok = call(&json!({"call": "parse", "source": source, "options": options}))?;
        let tree = ok.get_mut("tree").ok_or("no tree")?.take();
        for extensions in [&json!({}), &options] {
            check(&write(&tree, extensions), &source, &[])?;
        }
    }
    // A bare line end is not the canonical spelling in the class form.
    let mut ok = call(&json!({"call": "parse", "source": CLAIMED, "options": options}))?;
    let mut tree = ok.get_mut("tree").ok_or("no tree")?.take();
    let body = tree.pointer_mut("/children/0/source/body");
    *body.ok_or("no body")? = "term\n: para\n".into();
    check(
        &write(&tree, &json!({})),
        "term\\\n: para\n",
        &["field-unspellable", "structure-unspellable"],
    )
}

/// A closer behind the break stands on the next line, so the comment ends in front of it.
#[test]
fn a_break_behind_a_comment_at_the_end_of_a_pair_stays() -> Checked {
    for content in ["[a %% hi\n](url)", "{*a %% hi\n*}", "a[b %% hi\n]{.k} c"] {
        let source = format!("{{.hardbreaks}}\n::: details\n{content}\n:::\n");
        formatted(&source, &["carve.details"], &source)?;
    }
    Ok(())
}

/// C2-W-117: a comment takes the text behind it and the backslash of the break at the end.
#[test]
fn a_break_that_a_comment_takes_is_reported() -> Checked {
    for classes in [&["box", "hardbreaks"][..], &["box", "hardbreaks", "y"]] {
        let comment = json!({"type": "comment", "form": "line", "value": "hi"});
        let content = [text("a"), comment, text("b"), json!({"type": "hard_break"})];
        let paths = losses(classes, &content)?;
        assert_eq!(paths, ["1/value", "2/value", "3"], "{classes:?}");
    }
    Ok(())
}

/// The backslash stands between the carriage return and the line feed, so the second text keeps its value.
#[test]
fn a_carriage_return_before_a_backslash_is_kept() -> Checked {
    let content = [
        text(" a"),
        text(" b\r"),
        json!({"type": "hard_break"}),
        text("z"),
    ];
    assert_eq!(losses(&["box", "hardbreaks"], &content)?, ["0/value"]);
    assert_eq!(losses(&["hardbreaks"], &content)?, ["0/value", "1/value"]);
    Ok(())
}

/// The reply for a supplied div that holds one paragraph.
fn reply(classes: &[&str], content: &[Value]) -> Result<Value, Box<dyn std::error::Error>> {
    let paragraph = json!({"type": "paragraph", "children": content});
    let div = json!({"type": "div", "attrs": {"classes": classes}, "children": [paragraph]});
    let tree = json!({"type": "document", "astVersion": "3.0", "children": [div]});
    call(&json!({"call": "writeWithDiagnostics", "tree": tree, "options": {}}))
}

fn source_of(classes: &[&str], content: &[Value]) -> Result<String, Box<dyn std::error::Error>> {
    let ok = reply(classes, content)?;
    let source = ok.get("source").or_else(|| ok.get("output"));
    Ok(source
        .and_then(Value::as_str)
        .ok_or("no source")?
        .to_owned())
}

/// The paths of the losses below the paragraph of a supplied div.
fn losses(classes: &[&str], content: &[Value]) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let ok = reply(classes, content)?;
    let diagnostics = ok.get("diagnostics").and_then(Value::as_array);
    let paths = diagnostics
        .into_iter()
        .flatten()
        .filter_map(|d| d.get("path")?.as_str())
        .map(|path| {
            path.trim_start_matches("/children/0/children/0/children/")
                .to_owned()
        });
    Ok(paths.collect())
}

/// C2-L-034: the opener makes every line break hard, so a div that holds a soft break keeps its class.
#[test]
fn a_div_with_a_soft_break_takes_the_class_form() -> Checked {
    let content = [text("a"), json!({"type": "soft_break"}), text("b")];
    for (classes, expected) in [
        (&["hardbreaks"][..], "::: hardbreaks\na\nb\n:::\n"),
        (
            &["note", "hardbreaks"],
            "{.note .hardbreaks}\n:::\na\nb\n:::\n",
        ),
    ] {
        assert_eq!(losses(classes, &content)?, ["1"], "{classes:?}");
        assert_eq!(source_of(classes, &content)?, expected);
    }
    let mixed = [
        text("a"),
        json!({"type": "hard_break"}),
        text("b"),
        json!({"type": "soft_break"}),
        text("c"),
    ];
    assert_eq!(losses(&["hardbreaks"], &mixed)?, ["3"]);
    assert_eq!(
        source_of(&["hardbreaks"], &mixed)?,
        "::: hardbreaks\na\\\nb\nc\n:::\n"
    );
    Ok(())
}
