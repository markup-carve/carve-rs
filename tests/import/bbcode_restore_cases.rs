use carve::api::{self, ImportFormat, ImportOptions};
use serde_json::Value;

#[test]
fn staged_bbcode_cases() {
    let pack: Value = serde_json::from_str(include_str!("../data/restore-bbcode.json")).unwrap();
    let mut checked = 0;
    for case in pack["cases"].as_array().unwrap() {
        let expected = &case["expected"];
        let Some(tree) = expected.get("tree") else {
            continue;
        };
        let id = case["id"].as_str().unwrap();
        let mut options = ImportOptions::default();
        options.from = ImportFormat::Bbcode;
        let imported = api::import_document(case["input"].as_str().unwrap(), &options).unwrap();
        let mut actual: Value = serde_json::from_str(&api::encode_tree(&imported.tree)).unwrap();
        // As the shared fixture runner: document `data` and `extensions` count only where the case pins them.
        for key in ["data", "extensions"] {
            if tree.get(key).is_none() {
                actual.as_object_mut().unwrap().remove(key);
            }
        }
        assert_eq!(&actual, tree, "{id} tree");
        if let Some(carve) = expected["carve"].as_str() {
            assert_eq!(imported.source, carve, "{id} source");
        }
        let losses: Vec<_> = imported
            .diagnostics
            .iter()
            .filter(|entry| entry.channel.as_str() == "render-loss")
            .collect();
        let expected_losses = expected["losses"].as_array().unwrap();
        assert_eq!(
            losses.len(),
            expected_losses.len(),
            "{id} losses: {losses:?}"
        );
        for (actual, expected) in losses.iter().zip(expected_losses) {
            assert_eq!(
                actual.code.as_str(),
                expected["code"].as_str().unwrap(),
                "{id} loss code"
            );
            if expected.get("range").is_some() {
                assert_eq!(
                    serde_json::json!(actual.range),
                    expected["range"],
                    "{id} loss range"
                );
            }
            if expected.get("path").is_some() {
                assert_eq!(
                    serde_json::json!(actual.path),
                    expected["path"],
                    "{id} loss path"
                );
            }
        }
        checked += 1;
    }
    assert_eq!(checked, 30);
}
