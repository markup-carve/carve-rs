use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

#[test]
fn collapsed_outer_key_loss_is_reported() {
    let result = Carve::new()
        .import_from(
            "> [[b][k2] y][] and [z](u)",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    assert!(result.diagnostics.iter().any(|e| {
        e.code == "field-unspellable"
            && e.path.as_deref() == Some("/children/0/children/0/children/0/key")
    }));
}

fn imported_key(input: &str) -> String {
    let result = Carve::new()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    let tree: serde_json::Value =
        serde_json::from_str(&carve::api::encode_tree(&result.tree)).unwrap();
    tree["children"][0]["children"][0]["key"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn unresolved_inner_reference_contributes_plain_text_to_key() {
    assert_eq!(imported_key("[[b][k2] :sym: y][]"), "b y");
}

#[test]
fn resolved_inner_link_keeps_its_authored_key_spelling() {
    assert_eq!(imported_key("[a :sym: [b](u)][]"), "a :sym: [b](u)");
}
