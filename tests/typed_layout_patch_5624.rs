//! The layout record and the tree patch are typed values (carve-rs#5624).

use carve::Options;
use carve::api::{self, JsonPatch, SourceLayout};
use serde_json::json;

#[test]
fn a_layout_round_trips_through_json_and_serde() {
    let parsed = api::parse_with_layout("# T\n\nx\n", &Options::default()).unwrap();
    let text = parsed.layout.to_json();
    assert_eq!(SourceLayout::from_json(&text).unwrap(), parsed.layout);
    let read: SourceLayout = serde_json::from_str(&text).unwrap();
    assert_eq!(read, parsed.layout);
    assert_eq!(serde_json::to_string(&read).unwrap(), text);
}

#[test]
fn a_malformed_layout_is_refused_on_every_entry() {
    let bad = json!({"version": 3});
    assert!(matches!(
        api::validate_layout(bad.clone()),
        Err(api::Error::Layout { .. })
    ));
    assert!(SourceLayout::try_from(bad.clone()).is_err());
    assert!(SourceLayout::from_json("{").is_err());
    assert!(serde_json::from_value::<SourceLayout>(bad).is_err());
}

#[test]
fn a_patch_is_a_list_and_its_wire_form_is_unchanged() {
    let refused = JsonPatch::from_value(json!({"op": "remove"})).unwrap_err();
    assert!(matches!(&refused, api::Error::Patch { path, .. } if path.is_empty()));
    assert!(JsonPatch::from_json("1").is_err());
    let a = api::parse("a\n", &Options::default()).unwrap();
    let b = api::parse("b\n", &Options::default()).unwrap();
    let patch = api::diff_tree(&a, &b).unwrap();
    assert!(!patch.is_empty());
    assert!(api::diff_tree(&a, &a).unwrap().is_empty());
    let wire = serde_json::to_string(&patch).unwrap();
    assert_eq!(wire, patch.to_json());
    assert_eq!(JsonPatch::from_json(&wire).unwrap(), patch);
    let patched = api::apply_patch(&a, &patch, None).unwrap();
    assert_eq!(api::encode_tree(&patched), api::encode_tree(&b));
}
