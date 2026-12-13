use carve::api::{self, Carve, WriteOptions};

#[test]
fn joined_code_reports_only_later_boundaries() {
    for (count, wrapper) in [(2, "paragraph"), (3, "paragraph"), (4, "paragraph")] {
        let children = (0..count)
            .map(|index| format!(r#"{{"type":"code","value":"{index}"}}"#))
            .collect::<Vec<_>>()
            .join(",");
        let json = format!(
            r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"{wrapper}","children":[{children}]}}]}}"#
        );
        let tree = api::decode_tree(&json, &api::TreeReadOptions::default()).unwrap();
        let result = Carve::new()
            .write_with_diagnostics(&tree, &WriteOptions::default())
            .unwrap();
        let actual: Vec<_> = result
            .diagnostics
            .iter()
            .map(|entry| (entry.code.as_str(), entry.path.as_deref().unwrap_or("")))
            .collect();
        let expected: Vec<_> = (1..count)
            .map(|index| ("structure-unspellable", format!("/children/0/children/{index}")))
            .collect();
        assert_eq!(actual, expected.iter().map(|(code, path)| (*code, path.as_str())).collect::<Vec<_>>());
    }
}
