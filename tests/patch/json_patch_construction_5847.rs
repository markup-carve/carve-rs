//! carve-rs#5847: a malformed patch operation is refused when the patch is built.

use carve::api::{Error, JsonPatch};
use serde_json::json;

#[test]
fn every_construction_path_refuses_a_malformed_operation_at_its_path() {
    let wire = json!([{"op": "bogus", "path": ""}]);
    let errors = [
        JsonPatch::from_value(wire.clone()).unwrap_err(),
        JsonPatch::from_json(&wire.to_string()).unwrap_err(),
        JsonPatch::try_from(wire.clone()).unwrap_err(),
    ];
    for error in errors {
        assert!(matches!(error, Error::Patch { .. }), "{error:?}");
        assert_eq!(error.path(), Some("/0/op"));
    }
    assert!(serde_json::from_value::<JsonPatch>(wire).is_err());
}
