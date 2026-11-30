//! Port of the tab wrapper assertions in carve-js 0.1.17
//! `test/a-derived-accessible-name-does-not-come-back.test.ts` (carve-js#5827).

use carve::api::{self, ImportOptions};

fn import(html: &str) -> api::Imported {
    api::import_document(html, &ImportOptions::default()).unwrap()
}

#[test]
fn drops_the_generated_group_label() {
    for (kind, label) in [("tabs", "Tabs"), ("code-group", "Code examples")] {
        let imported = import(&format!(
            "<div class=\"{kind}\" aria-label=\"{label}\">x</div>"
        ));
        assert_eq!(imported.source, format!("::: {kind}\nx\n:::\n"), "{kind}");
        assert!(
            imported.diagnostics.is_empty(),
            "{kind}: {:?}",
            imported.diagnostics
        );
        let authored = import(&format!(
            "<div class=\"{kind}\" aria-label=\"Authored\">x</div>"
        ));
        assert!(
            authored.source.contains("aria-label=Authored"),
            "{}",
            authored.source
        );
    }
}

#[test]
fn keeps_a_label_when_tabs_is_a_secondary_class() {
    let imported = import("<div class=\"foo tabs\" aria-label=\"Tabs\">x</div>");
    assert_eq!(
        imported.source,
        "{.tabs aria-label=Tabs}\n::: foo\nx\n:::\n"
    );
}

fn import_json(html: &str, labels: &serde_json::Value) -> serde_json::Value {
    let request = serde_json::json!({
        "call": "importDocument", "from": "html", "source": html,
        "options": { "labels": labels },
    });
    let answer: serde_json::Value =
        serde_json::from_str(&api::json::call(&request.to_string())).unwrap();
    answer["ok"].clone()
}

#[test]
fn drops_a_name_the_labels_option_generated() {
    for (kind, key) in [("tabs", "tabsGroup"), ("code-group", "codeGroup")] {
        let html = format!("<div class=\"{kind}\" aria-label=\"Eigen\">x</div>");
        let translated = import_json(&html, &serde_json::json!({ key: "Eigen" }));
        assert_eq!(
            translated["source"],
            format!("::: {kind}\nx\n:::\n"),
            "{kind}"
        );
        assert_eq!(translated["diagnostics"], serde_json::json!([]), "{kind}");
        let other = import_json(&html, &serde_json::json!({}));
        assert_eq!(
            other["source"],
            format!("{{aria-label=Eigen}}\n::: {kind}\nx\n:::\n"),
            "{kind}"
        );
    }
}
