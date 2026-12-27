//! JSON writer targets read the settings of their typed counterparts (#6088).
use carve::api::json::call;
use serde::Deserialize;
use serde_json::{Value, json};

const TREE: &str = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"text","value":"a"},{"type":"soft_break"},{"type":"text","value":"b"}]}]}"#;

fn write(name: &str, target: &str, options: &str) -> String {
    call(&format!(
        r#"{{"call":"{name}","target":"{target}","tree":{TREE},"options":{{{options}}}}}"#,
    ))
}

#[derive(Deserialize)]
struct Success {
    ok: Output,
}

#[derive(Deserialize)]
struct Output {
    output: String,
    #[serde(rename = "suppressedDiagnostics")]
    suppressed: Option<usize>,
}

#[derive(Deserialize)]
struct Refusal {
    error: Detail,
}

#[derive(Deserialize)]
struct Detail {
    message: String,
    name: String,
    option: String,
    reason: String,
    status: u8,
}

#[test]
fn html_writes_the_requested_break() {
    for name in ["write", "writeWithDiagnostics"] {
        let reply = write(name, "html", r#""softBreak":"br""#);
        assert_eq!(
            reply,
            r#"{"ok":{"diagnostics":[],"output":"<p>a<br>\nb</p>"}}"#
        );
        let reply = write(name, "html", r#""softBreak":"space""#);
        assert_eq!(reply, r#"{"ok":{"diagnostics":[],"output":"<p>a b</p>"}}"#);
    }
}

#[test]
fn only_the_source_formatter_reads_normalize() {
    let source = r#"{"call":"format","source":"a","options":{"normalize":true}}"#;
    assert_eq!(call(source), r#"{"ok":{"diagnostics":[],"source":"a\n"}}"#);
    let request = format!(r#"{{"call":"write","tree":{TREE},"options":{{"normalize":false}}}}"#);
    assert!(call(&request).contains("unread-option"));
    assert!(write("write", "carve", r#""alignTables":true"#).contains("\"ok\""));
}

#[test]
fn wrong_stage_and_unknown_settings_have_distinct_errors() -> Result<(), serde_json::Error> {
    for name in ["write", "writeWithDiagnostics"] {
        for target in ["html", "carve", "plain", "ansi", "markdown"] {
            for option in ["normalize", "alignTables", "sections", "absent"] {
                if (option == "alignTables" && target == "carve")
                    || (option == "sections" && target == "html")
                {
                    continue;
                }
                let reply = write(name, target, &format!(r#""{option}":false"#));
                let error = serde_json::from_str::<Refusal>(&reply)?.error;
                assert_eq!(error.name, "CarveOptionError");
                assert_eq!(error.option, option);
                assert_eq!(error.status, 2);
                let reason = if option == "absent" {
                    "unknown-option"
                } else {
                    "unread-option"
                };
                assert_eq!(error.reason, reason, "{reply}");
            }
        }
    }
    Ok(())
}

#[test]
fn export_loss_limit_and_table_options_reach_the_same_writer() -> Result<(), serde_json::Error> {
    let source = "::: x\\nbody\\n:::\\n";
    let tree = r#"{"type":"document","astVersion":"3.0","children":[{"type":"div","attrs":{"classes":["x"]},"children":[{"type":"paragraph","children":[{"type":"text","value":"body"}]}]}]}"#;
    for (name, input) in [
        ("writeWithDiagnostics", format!(r#""tree":{tree}"#)),
        (
            "renderWithTablePreservation",
            format!(r#""source":"{source}""#),
        ),
    ] {
        for limit in [0, 1] {
            let reply = call(&format!(
                r#"{{"call":"{name}","target":"markdown",{input},"options":{{"maxLosses":{limit}}}}}"#,
            ));
            let output = serde_json::from_str::<Success>(&reply)?.ok;
            assert_eq!(output.output, "body\n");
            assert_eq!(output.suppressed, (limit == 0).then_some(1));
            assert_eq!(
                reply.contains("markdown-container-flattened"),
                limit == 1,
                "{reply}"
            );
        }
    }
    Ok(())
}

#[test]
fn tree_calls_validate_the_target_before_its_settings() {
    for name in ["write", "writeWithDiagnostics"] {
        let reply = write(name, "htlm", r#""softBreak":"br""#);
        assert!(reply.contains(r#""option":"target""#), "{reply}");
        assert!(reply.contains("known targets"), "{reply}");
        for target in ["html", "carve", "markdown", "ansi", "plain"] {
            let reply = write(name, target, r#""includes":null"#);
            assert!(reply.contains("unread-option"), "{reply}");
        }
    }
}

#[test]
fn strict_html_distinguishes_failure_from_a_capped_record() -> Result<(), serde_json::Error> {
    let heading = r#"{"type":"document","astVersion":"3.0","children":[{"type":"heading","level":6,"children":[{"type":"text","value":"H"}]}]}"#;
    let request = |name| {
        call(&format!(
            r#"{{"call":"{name}","target":"html","tree":{heading},"options":{{"headingShift":1,"strictLosses":true,"maxLosses":0}}}}"#,
        ))
    };
    let plain = request("write");
    assert!(plain.contains(r#""category":"render-loss""#), "{plain}");
    let recorded = request("writeWithDiagnostics");
    let output = serde_json::from_str::<Success>(&recorded)?.ok;
    assert!(output.output.is_empty());
    assert_eq!(output.suppressed, Some(1));
    Ok(())
}

#[test]
fn export_targets_do_not_consume_html_renderers() {
    for name in ["write", "writeWithDiagnostics"] {
        for target in ["markdown", "ansi", "plain"] {
            let reply = write(name, target, r#""renderers":{}"#);
            assert!(reply.contains("unread-option"), "{reply}");
        }
    }
}

#[test]
fn export_targets_preserve_smart_quote_configuration() {
    let request = r#"{"call":"writeWithDiagnostics","target":"plain","options":{"extensions":["carve.smartQuotes"],"renderers":{"carve.smartQuotes":{"standard":{"locale":"de"}}}},"tree":{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"glyph":"“","kind":"left_double_quote","source":"\"","type":"smart_punctuation"},{"type":"text","value":"Hi"},{"glyph":"”","kind":"right_double_quote","source":"\"","type":"smart_punctuation"}]}]}}"#;
    let reply = call(request);
    assert!(reply.contains(r#""output":"„Hi“\n""#), "{reply}");
}

#[test]
fn table_exports_keep_suppressed_parse_diagnostics() -> Result<(), serde_json::Error> {
    let resolver: carve::include::Resolver =
        std::sync::Arc::new(|_: &carve::include::Request<'_>| Err(carve::include::Cause::NotFound));
    let source = r"{{ part.crv }}\n\n".repeat(300);
    let request =
        format!(r#"{{"call":"renderWithTablePreservation","target":"plain","source":"{source}"}}"#);
    let reply =
        carve::api::json::call_with_includes(&request, carve::include::Includes::new(resolver));
    let output = serde_json::from_str::<Success>(&reply)?.ok;
    assert_eq!(output.suppressed, Some(200));
    Ok(())
}

#[test]
fn unread_html_setting_names_the_preservation_call() -> Result<(), serde_json::Error> {
    for name in ["renderWithTablePreservation", "assessTablePreservation"] {
        let reply = write(name, "html", r#""normalize":false"#);
        let error = serde_json::from_str::<Refusal>(&reply)?.error;
        assert_eq!(error.option, "normalize");
        assert_eq!(error.reason, "unread-option");
        assert_eq!(
            error.message,
            format!("option normalize: the call {name} does not read it")
        );
    }
    Ok(())
}

#[test]
fn allowed_snippet_losses_never_count_toward_the_html_limit() {
    let tree = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph",
        "children":[{"type":"snippet_use","mode":"inline","name":"foo"}]}]}"#;
    for name in ["write", "writeWithDiagnostics"] {
        for cap in [0, 1] {
            let reply = call(&format!(
                r#"{{"call":"{name}","target":"html","tree":{tree},"options":{{
                    "strictLosses":true,"allowLosses":["snippet-unresolved"],"maxLosses":{cap}
                }}}}"#
            ));
            assert_eq!(
                reply,
                r#"{"ok":{"diagnostics":[],"output":"<p>{{ $foo }}</p>"}}"#
            );
        }
    }
}

#[test]
fn table_assessment_never_reads_source_options() -> Result<(), serde_json::Error> {
    for target in ["html", "markdown", "ansi", "plain"] {
        let request = format!(
            r#"{{"call":"assessTablePreservation","source":"a","target":"{target}","options":{{"includes":{{}}}}}}"#
        );
        let refusal: Refusal = serde_json::from_str(&call(&request))?;
        assert_eq!(refusal.error.option, "includes");
        assert_eq!(refusal.error.reason, "unread-option");
        let render = request.replace("assessTablePreservation", "renderWithTablePreservation");
        let refusal: Refusal = serde_json::from_str(&call(&render))?;
        assert_eq!(refusal.error.reason, "invalid-value");
    }
    Ok(())
}

#[test]
fn a_supplied_layout_keeps_the_authored_spelling() {
    let call =
        |request: &Value| -> Value { serde_json::from_str(&call(&request.to_string())).unwrap() };
    for source in [
        "1. a\n2. b\n",
        "| a |\n+ b |\n",
        "[a][Foo  Bar]\n\n[Foo Bar]: u\n",
    ] {
        let parsed = call(&json!({"call":"parseWithLayout","source":source}));
        for name in ["write", "writeWithDiagnostics"] {
            let written = call(
                &json!({"call":name,"tree":parsed["ok"]["tree"],"layout":parsed["ok"]["layout"]}),
            );
            assert_eq!(written["ok"]["output"], source, "{name}");
            assert_eq!(written["ok"]["diagnostics"], json!([]), "{name}");
        }
    }
    let tree = json!({"type":"document","astVersion":"3.0","children":[]});
    let refused = call(&json!({"call":"write","tree":tree,"layout":{"version":0}}));
    assert_eq!(refused["error"]["name"], "CarveLayoutError", "{refused}");
    let absent = call(&json!({"call":"write","tree":tree,"layout":null}));
    assert_eq!(absent["ok"]["output"], "\n", "{absent}");
}
