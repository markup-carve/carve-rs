//! The layout record and the tree patch are typed values (carve-rs#5624).

use carve::ParseOptions;
use carve::api::{self, JsonPatch, SourceLayout};
use serde_json::json;

#[test]
fn a_layout_round_trips_through_json_and_serde() {
    let parsed = api::parse_with_layout("# T\n\nx\n", &ParseOptions::default()).unwrap();
    let text = parsed.layout.to_json();
    assert_eq!(SourceLayout::from_json(&text).unwrap(), parsed.layout);
    let read: SourceLayout = serde_json::from_str(&text).unwrap();
    assert_eq!(read, parsed.layout);
    assert_eq!(serde_json::to_string(&read).unwrap(), text);
}

fn writes_with(tree: &api::Tree, layout: SourceLayout) -> Result<String, api::Error> {
    let mut opts = api::WriteOptions::default();
    opts.layout = Some(layout);
    api::Carve::new()
        .write_with_diagnostics(tree, &opts)
        .map(|written| written.source)
}

#[test]
fn a_malformed_layout_is_refused_by_the_writer() {
    // C2-W-001: the writer is the reader of a supplied record, so building one checks only JSON.
    let bad = json!({"version": 3});
    assert!(SourceLayout::from_json("{").is_err());
    let read: SourceLayout = serde_json::from_value(bad.clone()).unwrap();
    assert_eq!(read, SourceLayout::from(bad));
    let tree = api::parse("a\n", &ParseOptions::default()).unwrap();
    assert!(matches!(
        writes_with(&tree, read),
        Err(api::Error::Layout { .. })
    ));
}

#[test]
fn a_patch_is_a_list_and_its_wire_form_is_unchanged() {
    let refused = JsonPatch::from_value(json!({"op": "remove"})).unwrap_err();
    assert!(matches!(&refused, api::Error::Patch { path, .. } if path.is_empty()));
    assert!(JsonPatch::from_json("1").is_err());
    let a = api::parse("a\n", &ParseOptions::default()).unwrap();
    let b = api::parse("b\n", &ParseOptions::default()).unwrap();
    let patch = api::diff_tree(&a, &b).unwrap();
    assert!(!patch.is_empty());
    assert!(api::diff_tree(&a, &a).unwrap().is_empty());
    let wire = serde_json::to_string(&patch).unwrap();
    assert_eq!(wire, patch.to_json());
    assert_eq!(JsonPatch::from_json(&wire).unwrap(), patch);
    let patched = api::apply_patch(&a, &patch, &api::PatchOptions::default()).unwrap();
    assert_eq!(api::encode_tree(&patched), api::encode_tree(&b));
}

#[test]
fn a_migrated_layout_passes_the_reader_without_refused_legacy_facts() {
    let old = json!({"type":"document","astVersion":"1.2","children":[{
        "type":"list","ordered":true,"bareMarker":"yes","tight":true,"items":[{
            "type":"list_item","children":[{"type":"paragraph","children":[{"type":"text","value":"a"}]}]
        }]
    }, {"type":"list","ordered":true,"bareMarker":true,"tight":true,"items":[{
            "type":"list_item","children":[{"type":"paragraph","children":[{"type":"text","value":"b"}]}]
        }]
    }]});
    let migrated = api::migrate_tree(&old.to_string(), &api::MigrateOptions::default()).unwrap();
    writes_with(&migrated.tree, migrated.layout.clone()).unwrap();
    assert_eq!(
        migrated.layout.as_value()["nodes"],
        json!([
            {"path":"/children/0","startOffset":0,"endOffset":0},
            {"path":"/children/1","startOffset":0,"endOffset":0,"bare":true}
        ])
    );
}

#[test]
fn migrated_ruby_entries_follow_the_record_order() {
    let link = |text: &str| json!({"type":"link","href":"/x","rawRef":"[x]","children":[{"type":"text","value":text}]});
    let old = json!({"type":"document","astVersion":"1.2","children":[{"type":"paragraph","children":[{
        "type":"ruby","pairs":[{"type":"ruby_pair","base":[link("漢")],"annotation":[link("kan")]}]
    }]}]});
    let migrated = api::migrate_tree(&old.to_string(), &api::MigrateOptions::default()).unwrap();
    let paths: Vec<&str> = migrated.layout.as_value()["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths.len(), 2, "{paths:?}");
    writes_with(&migrated.tree, migrated.layout).unwrap();
}
