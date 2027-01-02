//! carve-rs#6524: a format call refuses `includes` and never calls the resolver (C2-N-005, C2-T-005, C2-H-137).

use carve::api::json::{call, call_with_includes};
use carve::api::{self, Carve, Cause, Error, FormatOptions, Includes, StandardExtension};
use serde_json::{Value, json};
use std::sync::Arc;

const CALLS: [&str; 3] = ["format", "formatWithDiagnostics", "formatSourcePatch"];
const SOURCES: [&str; 4] = ["{{ a.crv }}\n", "a\n", "", "> - {{ a.crv }}\n"];

/// A resolver that fails the test when a call reaches it.
fn unread() -> Includes {
    Includes::new(Arc::new(|request| -> Result<_, Cause> {
        panic!("the resolver was asked for {}", request.path)
    }))
}

fn refusal(name: &str) -> Value {
    json!({"error": {
        "category": "usage",
        "message": format!("option includes: the call {name} does not read it"),
        "name": "CarveOptionError",
        "option": "includes",
        "path": "/includes",
        "reason": "unread-option",
        "status": 2,
    }})
}

fn reply(text: &str) -> Value {
    serde_json::from_str(text).expect("JSON reply")
}

#[test]
fn a_request_that_names_includes_is_refused() {
    for name in CALLS {
        for source in SOURCES {
            for includes in [json!({"root": "/docs"}), json!({}), json!(null), json!(1)] {
                let options = json!({"includes": includes, "extensions": ["carve.tabs"]});
                let request = json!({"call": name, "source": source, "options": options});
                assert_eq!(reply(&call(&request.to_string())), refusal(name));
                let both = call_with_includes(&request.to_string(), unread());
                assert_eq!(reply(&both), refusal(name));
            }
        }
    }
}

#[test]
fn a_host_resolver_is_refused() {
    for name in CALLS {
        for source in SOURCES {
            for request in [
                json!({"call": name, "source": source}),
                json!({"call": name, "sourceBytes": source.as_bytes()}),
                json!({"call": name, "source": source, "options": {"normalize": true}}),
            ] {
                let answer = call_with_includes(&request.to_string(), unread());
                assert_eq!(reply(&answer), refusal(name));
            }
        }
    }
}

#[test]
fn the_rust_field_is_refused() {
    let mut options =
        FormatOptions::default().with_writer_extensions([StandardExtension::Tabs.into()]);
    options.includes = Some(unread());
    let host = Carve::new();
    for source in SOURCES {
        for error in [
            host.format(source, &options).expect_err("format"),
            host.format(b"\xff{{ a.crv }}", &options)
                .expect_err("bytes"),
            host.format_with_diagnostics(source, &options)
                .expect_err("format with diagnostics"),
            api::format_source_patch(source, &options).expect_err("source patch"),
        ] {
            assert!(matches!(&error, Error::Option { .. }), "{error:?}");
            assert_eq!(error.category(), "usage");
            assert_eq!(error.path(), Some("/includes"));
            assert_eq!(error.reason(), Some("unread-option"));
        }
    }
}

#[test]
fn without_includes_the_directive_stays() {
    let request = |name: &str| json!({"call": name, "source": "{{ a.crv }}\n"}).to_string();
    for name in ["format", "formatWithDiagnostics"] {
        assert_eq!(
            call(&request(name)),
            r#"{"ok":{"diagnostics":[],"source":"{{ a.crv }}\n"}}"#
        );
    }
    let patch = reply(&call(&request("formatSourcePatch")));
    assert_eq!(patch["ok"]["status"], "ready", "{patch}");
    assert!(patch["ok"].get("diagnostics").is_none(), "{patch}");
}
