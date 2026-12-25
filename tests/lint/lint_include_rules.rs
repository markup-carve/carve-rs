use carve::api::json::{call, call_with_includes};
use carve::api::{self, Error, LintOptions, RuleSetting};
use carve::include::{Cause, Includes, Request};
use serde_json::{Value, json};
use std::sync::Arc;

fn reply(text: &str) -> Value {
    serde_json::from_str(text).expect("JSON")
}

fn catalog_ids(wanted: impl Fn(Option<&str>) -> bool) -> Vec<String> {
    let catalog = reply(include_str!("../../spec-data/lint-rules.json"));
    catalog["rules"]
        .as_array()
        .expect("rules")
        .iter()
        .filter(|row| wanted(row["channel"].as_str()))
        .map(|row| row["id"].as_str().expect("id").to_string())
        .collect()
}

#[test]
fn lint_counts_the_include_failures_past_the_cap() {
    let includes = Includes::new(Arc::new(|request: &Request<'_>| {
        Err(if request.path == "../x.crv" {
            Cause::OutsideRoot
        } else {
            Cause::NotFound
        })
    }));
    let lint = |missing: usize| {
        let source = "{{ missing.crv }}\n\n".repeat(missing) + "{{ ../x.crv }}\n";
        let request = json!({"call": "lint", "source": source});
        let result = reply(&call_with_includes(&request.to_string(), includes.clone()));
        let codes: Vec<String> = result["ok"]["diagnostics"]
            .as_array()
            .expect("diagnostics")
            .iter()
            .map(|entry| entry["code"].as_str().expect("code").to_string())
            .collect();
        (codes, result["ok"]["suppressedDiagnostics"].clone())
    };

    assert_eq!(lint(100), (vec!["include-not-found".into(); 100], json!(1)));
    assert_eq!(lint(103).1, json!(4));

    let (codes, suppressed) = lint(99);
    assert_eq!(codes.len(), 100);
    assert_eq!(codes[99], "include-outside-root");
    assert_eq!(suppressed, json!(0));
}

#[test]
fn rules_refuses_every_id_outside_the_lint_channel() {
    let refused = catalog_ids(|channel| channel != Some("lint"));
    for id in [
        "include-not-found",
        "include-no-resolver",
        "include-outside-root",
    ] {
        assert!(refused.iter().any(|known| known == id), "{id}");
    }
    for id in refused {
        for (state, setting) in [("on", RuleSetting::On), ("off", RuleSetting::Off)] {
            let request =
                json!({"call": "lint", "source": "x", "options": {"rules": {&id: state}}});
            let error = &reply(&call(&request.to_string()))["error"];
            assert_eq!(error["option"], "rules", "{id}: {error}");
            assert_eq!(error["path"], "/rules", "{id}: {error}");

            let mut opts = LintOptions::default();
            opts.rules.insert(id.clone(), setting);
            let error = api::lint("x", &opts).expect_err(&id);
            assert!(matches!(&error, Error::Option { option, .. } if option == "rules"));
            assert_eq!(
                error.to_string(),
                format!("option rules: invalid rule {id}")
            );
            assert!(api::prepare_lint("x", &opts).is_err(), "{id}");
        }
    }
    for id in catalog_ids(|channel| channel == Some("lint")) {
        let mut opts = LintOptions::default();
        opts.rules.insert(id.clone(), RuleSetting::Off);
        assert!(api::lint("x", &opts).is_ok(), "{id}");
    }
}

#[test]
fn a_clean_document_has_no_suppressed_diagnostics() {
    assert_eq!(
        reply(&call(r#"{"call":"lint","source":"Clean text.\n"}"#)),
        json!({"ok": {"diagnostics": [], "suppressedDiagnostics": 0}})
    );
}
