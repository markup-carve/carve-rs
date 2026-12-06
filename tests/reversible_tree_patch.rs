use carve::api::{
    self, Error, Options, PatchDirection, TreeChangeKind, TreeReadOptions,
    apply_reversible_tree_patch, create_reversible_tree_patch, summarize_tree_changes,
};

#[test]
fn reversible_patch_roundtrip_and_summary() {
    let before = api::parse("a\n", &Options::default()).unwrap();
    let after = api::parse("b\n", &Options::default()).unwrap();
    let patch = create_reversible_tree_patch(&before, &after, TreeReadOptions::default()).unwrap();
    let serialized = serde_json::to_string(&patch).unwrap();
    let restored: api::ReversibleTreePatch = serde_json::from_str(&serialized).unwrap();
    assert_eq!(restored, patch);
    assert_eq!(
        api::encode_tree(
            &apply_reversible_tree_patch(
                &before,
                &patch,
                PatchDirection::Forward,
                TreeReadOptions::default()
            )
            .unwrap()
        ),
        api::encode_tree(&after)
    );
    assert_eq!(
        api::encode_tree(
            &apply_reversible_tree_patch(
                &after,
                &patch,
                PatchDirection::Inverse,
                TreeReadOptions::default()
            )
            .unwrap()
        ),
        api::encode_tree(&before)
    );
    let changes = summarize_tree_changes(&before, &after).unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].kind, TreeChangeKind::Changed);
    assert_eq!(changes[0].path, "/children/0/children/0");
    assert_eq!(changes[0].field.as_deref(), Some("value"));
}

#[test]
fn stale_and_corrupt_result_are_atomic_refusals() {
    let before = api::parse("a\n", &Options::default()).unwrap();
    let after = api::parse("b\n", &Options::default()).unwrap();
    let other = api::parse("c\n", &Options::default()).unwrap();
    let mut patch =
        create_reversible_tree_patch(&before, &after, TreeReadOptions::default()).unwrap();
    let untouched = api::encode_tree(&other);
    assert!(matches!(
        apply_reversible_tree_patch(&other, &patch, PatchDirection::Forward, TreeReadOptions::default()),
        Err(Error::ReversiblePatch { path, reason }) if path.is_empty() && reason == "stale-input"
    ));
    assert_eq!(api::encode_tree(&other), untouched);
    patch.after_fingerprint = format!("sha256:{}", "0".repeat(64));
    assert!(matches!(
        apply_reversible_tree_patch(&before, &patch, PatchDirection::Forward, TreeReadOptions::default()),
        Err(Error::ReversiblePatch { path, reason }) if path == "/afterFingerprint" && reason == "result-fingerprint-mismatch"
    ));
}

#[test]
fn json_boundary_exposes_offline_patch() {
    let before = api::parse("a\n", &Options::default()).unwrap();
    let after = api::parse("b\n", &Options::default()).unwrap();
    let request = serde_json::json!({"call":"createReversibleTreePatch", "a": serde_json::from_str::<serde_json::Value>(&api::encode_tree(&before)).unwrap(), "b": serde_json::from_str::<serde_json::Value>(&api::encode_tree(&after)).unwrap()});
    let response: serde_json::Value =
        serde_json::from_str(&api::json::call(&request.to_string())).unwrap();
    assert_eq!(
        response
            .pointer("/ok/patch/version")
            .and_then(serde_json::Value::as_u64),
        Some(2)
    );
    let request = serde_json::json!({"call":"applyReversibleTreePatch", "tree": serde_json::from_str::<serde_json::Value>(&api::encode_tree(&before)).unwrap(), "patch": response.pointer("/ok/patch").unwrap(), "direction":"forward"});
    let applied: serde_json::Value =
        serde_json::from_str(&api::json::call(&request.to_string())).unwrap();
    assert_eq!(
        applied.pointer("/ok/tree"),
        serde_json::from_str::<serde_json::Value>(&api::encode_tree(&after))
            .ok()
            .as_ref()
    );
}
