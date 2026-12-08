use super::{Error, Tree};

#[test]
fn malformed_imported_tree_is_an_error() {
    for n in 0..256 {
        let invalid_children = [
            serde_json::json!(format!("not an array {n}")),
            serde_json::json!(n),
            serde_json::json!(n % 2 == 0),
            serde_json::json!({"value": n}),
        ];
        for children in invalid_children {
            let value = serde_json::json!({
                "type": "document",
                "astVersion": "3.0",
                "children": children
            });
            let result = Tree::trusted_imported_value(value.into());
            assert!(matches!(result, Err(Error::Tree(_))));
        }
    }
}
