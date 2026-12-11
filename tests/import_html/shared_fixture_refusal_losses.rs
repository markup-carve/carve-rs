//! The shared HTML fixtures that refuse under `strictLosses` name the losses that fail the import;
//! the refusal carries their codes (the main runner checks only the refusal category).

use carve::api::{self, Error, ImportOptions};
use serde_json::Value;

fn case_file(name: &str) -> Value {
    let path = format!(
        "{}/spec-conformance/import/html/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_slice(&std::fs::read(path).expect("fixture file")).expect("fixture JSON")
}

fn options(fixture: &Value) -> ImportOptions {
    let mut options = ImportOptions::default();
    options.strict_losses = fixture["strictLosses"].as_bool().unwrap_or(false);
    if let Some(labels) = fixture["labels"].as_object() {
        let mut typed = carve::api::Labels::default();
        for (key, label) in labels {
            typed
                .set(key, label.as_str().expect("label"))
                .expect("known label key");
        }
        options.labels = Some(typed);
    }
    options
}

#[test]
fn render_loss_refusals_carry_the_failing_codes() {
    let mut checked = 0;
    for name in ["tests.json", "tickets.json", "tickets-extra.json"] {
        let file = case_file(name);
        for case in file["cases"].as_array().expect("cases") {
            let expected = &case["expected"];
            if expected["refusal"] != "render-loss" {
                continue;
            }
            let id = case["id"].as_str().expect("id");
            let result = api::import_document(
                case["input"].as_str().expect("input"),
                &options(&case["options"]),
            );
            let Err(Error::Render { diagnostics, .. }) = result else {
                panic!("{id}: expected a render-loss refusal, got {result:?}");
            };
            let mut want: Vec<&str> = expected["losses"]
                .as_array()
                .expect("losses")
                .iter()
                .map(|loss| loss["code"].as_str().expect("code"))
                .collect();
            let mut got: Vec<&str> = diagnostics.iter().map(|e| e.code.as_str()).collect();
            want.sort_unstable();
            got.sort_unstable();
            assert_eq!(got, want, "{id}");
            checked += 1;
        }
    }
    assert!(checked >= 5, "render-loss refusal cases: {checked}");
}
