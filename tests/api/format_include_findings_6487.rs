//! C2-T-024: `format` counts the include failures past the cap (carve-rs#6487).

use carve::api::json::{call, call_with_includes};
use carve::api::{Carve, FormatOptions, IncludeAnswer, Input};
use carve::include::{Cause, Includes, Request};
use serde_json::{Value, json};
use std::sync::Arc;

const CAP: usize = 100;

fn missing_files() -> Includes {
    Includes::new(Arc::new(|request: &Request<'_>| match request.path {
        "many.crv" => Ok(IncludeAnswer::new(missing(150).into_bytes(), "many.crv")),
        _ => Err(Cause::NotFound),
    }))
}

fn missing(count: usize) -> String {
    let lines: Vec<String> = (0..count)
        .map(|n| format!("{{{{ missing-{n}.crv }}}}\n"))
        .collect();
    lines.join("\n")
}

fn with_resolver() -> FormatOptions {
    let mut options = FormatOptions::default();
    options.includes = Some(missing_files());
    options
}

fn ok(reply: &str) -> Value {
    let reply: Value = serde_json::from_str(reply).expect("JSON");
    reply["ok"].clone()
}

#[test]
fn format_counts_the_include_failures_past_the_cap() {
    for (count, held_back) in [(1, 0), (99, 0), (100, 0), (101, 1), (300, 200)] {
        let source = missing(count);
        let bytes = [source.as_bytes(), b"\n\xff\n"].concat();
        for input in [Input::Text(&source), Input::Bytes(&bytes)] {
            let result = Carve::new()
                .format_with_diagnostics(input, &with_resolver())
                .expect("format");
            assert_eq!(result.diagnostics.len(), count.min(CAP), "{count}");
            assert_eq!(result.suppressed_diagnostics, held_back, "{count}");
        }
        let result = Carve::new()
            .format_with_diagnostics(&source, &with_resolver())
            .expect("format");
        assert_eq!(result.source, source);

        for name in ["format", "formatWithDiagnostics"] {
            let request = json!({"call": name, "source": source}).to_string();
            let result = ok(&call_with_includes(&request, missing_files()));
            let expected = (held_back > 0).then_some(held_back);
            assert_eq!(result["suppressedDiagnostics"], json!(expected), "{name}");
        }
    }
}

#[test]
fn the_cap_counts_failures_inside_an_included_file() {
    let source = "{{ many.crv }}\n";
    let result = Carve::new()
        .format_with_diagnostics(source, &with_resolver())
        .expect("format");
    assert_eq!(result.source, source);
    assert_eq!(result.diagnostics.len(), CAP);
    assert_eq!(result.suppressed_diagnostics, 50);
}

/// C2-N-005: `format` reports no `include-no-resolver`, so it holds none back.
#[test]
fn format_without_a_resolver_holds_nothing_back() {
    let source = missing(300);
    for extensions in [json!([]), json!(["carve.tabs"])] {
        let request = json!({
            "call": "formatWithDiagnostics", "source": source, "options": {"extensions": extensions},
        });
        let result = ok(&call(&request.to_string()));
        assert_eq!(result["diagnostics"], json!([]));
        assert_eq!(result["suppressedDiagnostics"], Value::Null);
    }
}
