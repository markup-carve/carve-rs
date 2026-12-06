//! carve-rs#5059: `ImportOptions::labels`, the 0.1.14
//! `HtmlImportOptions::labels` map, as carve-js `importDocument` reads it.

use carve::api::{self, Carve, Error, ImportFormat, ImportOptions, LossOptions};
use serde_json::json;
use std::collections::BTreeMap;

fn refusal(message: &str) -> Error {
    Error::Option {
        option: "labels".into(),
        message: message.into(),
    }
}

fn options(labels: &[(&str, &str)]) -> ImportOptions {
    {
        let mut value = ImportOptions::default();
        value.labels = labels
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect::<BTreeMap<_, _>>();
        value
    }
}

#[test]
fn drops_the_name_a_translated_label_generated() {
    let opts = options(&[("tabsGroup", "Registerkarten")]);
    let imported = api::import_document(
        "<div class=\"tabs\" aria-label=\"Registerkarten\">x</div>",
        &opts,
    )
    .unwrap();
    assert_eq!(imported.source, "::: tabs\nx\n:::\n");
    assert!(
        imported.diagnostics.is_empty(),
        "{:?}",
        imported.diagnostics
    );
}

#[test]
fn each_group_reads_its_own_key() {
    for (kind, key, other) in [
        ("tabs", "tabsGroup", "codeGroup"),
        ("code-group", "codeGroup", "tabsGroup"),
    ] {
        let html = format!("<div class=\"{kind}\" aria-label=\"Eigen\">x</div>");
        let own = api::import_document(&html, &options(&[(key, "Eigen")])).unwrap();
        assert_eq!(own.source, format!("::: {kind}\nx\n:::\n"), "{kind}");
        let foreign = api::import_document(&html, &options(&[(other, "Eigen")])).unwrap();
        assert_eq!(
            foreign.source,
            format!("{{aria-label=Eigen}}\n::: {kind}\nx\n:::\n"),
            "{kind}"
        );
    }
}

#[test]
fn a_key_left_out_keeps_its_english_default() {
    let opts = options(&[("tabsGroup", "Registerkarten")]);
    let imported = api::import_document(
        "<div class=\"code-group\" aria-label=\"Code examples\">x</div>",
        &opts,
    )
    .unwrap();
    assert_eq!(imported.source, "::: code-group\nx\n:::\n");
    // The translated key replaces the English default for its own group.
    let english =
        api::import_document("<div class=\"tabs\" aria-label=\"Tabs\">x</div>", &opts).unwrap();
    assert_eq!(english.source, "{aria-label=Tabs}\n::: tabs\nx\n:::\n");
}

#[test]
fn an_unknown_key_is_ignored() {
    // Shared fixture test-html-c0df670900 (C2-M-101): the importer reads no other key.
    let opts = options(&[("tabGroup", "Registerkarten")]);
    let imported = api::import_document("<p>x</p>", &opts).unwrap();
    assert_eq!(imported.source, "x\n");
}

#[test]
fn import_from_html_reads_the_map() {
    let opts = options(&[("tabsGroup", "Registerkarten")]);
    let imported = Carve::default()
        .import_from(
            "<div class=\"tabs\" aria-label=\"Registerkarten\">x</div>",
            ImportFormat::Html,
            &opts,
            &LossOptions::default(),
        )
        .unwrap();
    assert_eq!(imported.source, "::: tabs\nx\n:::\n");
}

#[test]
fn matches_the_json_boundary() {
    let html = "<div class=\"tabs\" aria-label=\"Registerkarten\">x</div>";
    let request = json!({
        "call": "importDocument", "from": "html", "source": html,
        "options": { "labels": { "tabsGroup": "Registerkarten" } },
    });
    let answer: serde_json::Value =
        serde_json::from_str(&api::json::call(&request.to_string())).unwrap();
    let rust = api::import_document(html, &options(&[("tabsGroup", "Registerkarten")])).unwrap();
    assert_eq!(answer["ok"]["source"], json!(rust.source));
}

#[test]
fn from_json_reads_labels() {
    let read = ImportOptions::from_json(Some(&json!({
        "from": "html", "labels": { "tabsGroup": "Registerkarten" },
    })))
    .unwrap();
    assert_eq!(read, options(&[("tabsGroup", "Registerkarten")]));
    assert!(
        ImportOptions::from_json(Some(&json!({"from": "html", "labels": {"nope": "x"}}))).is_ok()
    );
    assert_eq!(
        ImportOptions::from_json(Some(&json!({"from": "html", "labels": {"tabsGroup": 1}}))),
        Err(refusal("tabsGroup is not a string"))
    );
    assert_eq!(
        ImportOptions::from_json(Some(&json!({"from": "html", "labels": []}))),
        Err(refusal("not an object"))
    );
}
