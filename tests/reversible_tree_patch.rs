use carve::api::{
    self, Error, ParseOptions, PatchDirection, RenderOptions, TreeChangeKind, TreeReadOptions,
    apply_reversible_tree_patch, create_reversible_tree_patch, summarize_tree_changes,
};

#[test]
fn reversible_patch_roundtrip_and_summary() {
    let before = api::parse("a\n", &ParseOptions::default()).unwrap();
    let after = api::parse("b\n", &ParseOptions::default()).unwrap();
    let patch = create_reversible_tree_patch(&before, &after, &TreeReadOptions::default()).unwrap();
    let serialized = serde_json::to_string(&patch).unwrap();
    let restored: api::ReversibleTreePatch = serde_json::from_str(&serialized).unwrap();
    assert_eq!(restored, patch);
    assert_eq!(
        api::encode_tree(
            &apply_reversible_tree_patch(
                &before,
                &patch,
                PatchDirection::Forward,
                &TreeReadOptions::default()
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
                &TreeReadOptions::default()
            )
            .unwrap()
        ),
        api::encode_tree(&before)
    );
    let changes =
        summarize_tree_changes(&before, &after, &carve::api::TreeReadOptions::default()).unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].kind, TreeChangeKind::Changed);
    assert_eq!(changes[0].path, "/children/0/children/0");
    assert_eq!(changes[0].field.as_deref(), Some("value"));
}

#[test]
fn stale_and_corrupt_result_are_atomic_refusals() {
    let before = api::parse("a\n", &ParseOptions::default()).unwrap();
    let after = api::parse("b\n", &ParseOptions::default()).unwrap();
    let other = api::parse("c\n", &ParseOptions::default()).unwrap();
    let mut patch =
        create_reversible_tree_patch(&before, &after, &TreeReadOptions::default()).unwrap();
    let untouched = api::encode_tree(&other);
    assert!(matches!(
        apply_reversible_tree_patch(&other, &patch, PatchDirection::Forward, &TreeReadOptions::default()),
        Err(Error::ReversiblePatch { path, reason, .. }) if path.is_empty() && reason == "stale-input"
    ));
    assert_eq!(api::encode_tree(&other), untouched);
    patch.after_fingerprint = format!("sha256:{}", "0".repeat(64));
    assert!(matches!(
        apply_reversible_tree_patch(&before, &patch, PatchDirection::Forward, &TreeReadOptions::default()),
        Err(Error::ReversiblePatch { path, reason, .. }) if path == "/afterFingerprint" && reason == "result-fingerprint-mismatch"
    ));
}

#[test]
fn json_boundary_exposes_offline_patch() {
    let before = api::parse("a\n", &ParseOptions::default()).unwrap();
    let after = api::parse("b\n", &ParseOptions::default()).unwrap();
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

#[test]
fn one_thousand_endpoint_variants_replay_exactly() {
    for index in 0..1_000 {
        let (before_source, after_source) = match index % 4 {
            0 => (format!("item {index}\n"), format!("item {}\n", index + 1)),
            1 => (
                format!("# item {index}\n"),
                format!("# item {}\n", index + 1),
            ),
            2 => (
                format!("- item {index}\n"),
                format!("- item {}\n", index + 1),
            ),
            _ => (
                format!("> item {index}\n"),
                format!("> item {}\n", index + 1),
            ),
        };
        let before = api::parse(&before_source, &ParseOptions::default()).unwrap();
        let after = api::parse(&after_source, &ParseOptions::default()).unwrap();
        let patch =
            create_reversible_tree_patch(&before, &after, &TreeReadOptions::default()).unwrap();
        let forward = apply_reversible_tree_patch(
            &before,
            &patch,
            PatchDirection::Forward,
            &TreeReadOptions::default(),
        )
        .unwrap();
        let inverse = apply_reversible_tree_patch(
            &after,
            &patch,
            PatchDirection::Inverse,
            &TreeReadOptions::default(),
        )
        .unwrap();
        assert_eq!(api::encode_tree(&forward), api::encode_tree(&after));
        assert_eq!(api::encode_tree(&inverse), api::encode_tree(&before));
    }
}

#[test]
fn inserted_sibling_keeps_survivors_and_deep_tree_is_readable() {
    let opts = RenderOptions::default();
    let before = api::parse("a\n\nb\n", &opts.parse_options()).unwrap();
    let after = api::parse("x\n\na\n\nb\n", &opts.parse_options()).unwrap();
    let changes =
        summarize_tree_changes(&before, &after, &carve::api::TreeReadOptions::default()).unwrap();
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(changes[0].kind, TreeChangeKind::Added);
    assert_eq!(changes[0].path, "/children/0");
    let mut node = serde_json::json!({"type":"paragraph","children":[{"type":"text","value":"x"}]});
    for _ in 0..130 {
        node = serde_json::json!({"type":"block_quote","children":[node]});
    }
    let tree = serde_json::json!({"type":"document","astVersion":"3.0","children":[node]});
    let deep = api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default()).unwrap();
    assert!(
        summarize_tree_changes(&deep, &deep, &carve::api::TreeReadOptions::default())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn host_identified_sibling_swap_reports_moves() {
    let wrap = |first: (&str, &str), second: (&str, &str)| {
        serde_json::json!({"type":"document","astVersion":"3.0",
        "children":[
            {"type":"paragraph","id":first.0,"children":[{"type":"text","value":first.1}]},
            {"type":"paragraph","id":second.0,"children":[{"type":"text","value":second.1}]}
        ]})
    };
    let before = api::decode_tree(
        &wrap(("a", "A"), ("b", "B")).to_string(),
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    let after = api::decode_tree(
        &wrap(("b", "B"), ("a", "A")).to_string(),
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    let changes =
        summarize_tree_changes(&before, &after, &carve::api::TreeReadOptions::default()).unwrap();
    assert!(
        changes
            .iter()
            .all(|change| change.kind == TreeChangeKind::Moved),
        "{changes:?}"
    );
    assert!(!changes.is_empty());
}

#[test]
fn identified_swap_with_addition_and_changed_id() {
    let decode = |rows: &[(&str, &str)]| {
        let children: Vec<_> = rows
            .iter()
            .map(|(id, text)| {
                serde_json::json!({
                    "type":"paragraph", "id":id,
                    "children":[{"type":"text","value":text}]
                })
            })
            .collect();
        let value = serde_json::json!({"type":"document","astVersion":"3.0",
                "children":children});
        api::decode_tree(&value.to_string(), &api::TreeReadOptions::default()).unwrap()
    };
    let before = decode(&[("a", "A"), ("b", "B")]);
    let with_addition = decode(&[("b", "B"), ("a", "A"), ("c", "C")]);
    let changes = summarize_tree_changes(
        &before,
        &with_addition,
        &carve::api::TreeReadOptions::default(),
    )
    .unwrap();
    assert_eq!(
        changes
            .iter()
            .filter(|change| change.kind == TreeChangeKind::Moved)
            .count(),
        1,
        "{changes:?}"
    );
    assert_eq!(
        changes
            .iter()
            .filter(|change| change.kind == TreeChangeKind::Added)
            .count(),
        1,
        "{changes:?}"
    );
    let changed_id = decode(&[("b", "B"), ("new-a", "A")]);
    let changes = summarize_tree_changes(
        &before,
        &changed_id,
        &carve::api::TreeReadOptions::default(),
    )
    .unwrap();
    assert!(
        !changes
            .iter()
            .any(|change| change.kind == TreeChangeKind::Moved && change.path == "/children/1"),
        "{changes:?}"
    );
}

#[test]
fn invalid_replayed_tree_reports_result_path() {
    let before = api::parse("a\n", &ParseOptions::default()).unwrap();
    let after = api::parse("b\n", &ParseOptions::default()).unwrap();
    let mut patch =
        create_reversible_tree_patch(&before, &after, &TreeReadOptions::default()).unwrap();
    patch.forward = api::JsonPatch::from_value(serde_json::json!([
        {"op":"remove","path":"/astVersion"}
    ]))
    .unwrap();
    let error = apply_reversible_tree_patch(
        &before,
        &patch,
        PatchDirection::Forward,
        &TreeReadOptions::default(),
    )
    .unwrap_err();
    assert!(
        matches!(error, Error::ReversiblePatch { path, reason, .. } if path.starts_with("/result") && reason == "replay-refused")
    );
}

#[test]
fn source_segments_are_ignored_but_extension_data_is_not() {
    let source = api::parse("a\n", &ParseOptions::default()).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&api::encode_tree(&source)).unwrap();
    value["children"][0]["segments"] = serde_json::json!([{
        "startLine":1,"endLine":1,"startColumn":1,"endColumn":2,
        "startOffset":0,"endOffset":1
    }]);
    let with_segments =
        api::decode_tree(&value.to_string(), &api::TreeReadOptions::default()).unwrap();
    let changes = summarize_tree_changes(
        &source,
        &with_segments,
        &carve::api::TreeReadOptions::default(),
    )
    .unwrap();
    assert!(changes.is_empty(), "{changes:?}");

    value["extensions"] =
        serde_json::json!([{"name":"ex.opaque","version":"1","required":false,"slots":[]}]);
    value["children"][0]["data"] = serde_json::json!({"ex.opaque":{"segments":[1,2]}});
    let first = api::decode_tree(&value.to_string(), &api::TreeReadOptions::default()).unwrap();
    value["children"][0]["data"]["ex.opaque"]["segments"] = serde_json::json!([1, 3]);
    let second = api::decode_tree(&value.to_string(), &api::TreeReadOptions::default()).unwrap();
    assert!(
        !summarize_tree_changes(&first, &second, &carve::api::TreeReadOptions::default())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn identified_node_crosses_unidentified_sibling() {
    let identified =
        serde_json::json!({"type":"paragraph","id":"a","children":[{"type":"text","value":"A"}]});
    let plain =
        serde_json::json!({"type":"paragraph","children":[{"type":"text","value":"plain"}]});
    let wrap = |children| {
        serde_json::json!({"type":"document","astVersion":"3.0",
        "children":children})
    };
    let before = api::decode_tree(
        &wrap(vec![identified.clone(), plain.clone()]).to_string(),
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    let after = api::decode_tree(
        &wrap(vec![plain, identified]).to_string(),
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    let changes =
        summarize_tree_changes(&before, &after, &carve::api::TreeReadOptions::default()).unwrap();
    assert!(
        changes
            .iter()
            .any(|change| change.kind == TreeChangeKind::Moved && change.path == "/children/1"),
        "{changes:?}"
    );
}

#[test]
fn replacement_shift_preserves_survivor_and_data_array_is_field_change() {
    let before = api::parse("a\n\nb\n", &ParseOptions::default()).unwrap();
    let after = api::parse("b\n\nc\n", &ParseOptions::default()).unwrap();
    let changes =
        summarize_tree_changes(&before, &after, &carve::api::TreeReadOptions::default()).unwrap();
    assert!(
        !changes
            .iter()
            .any(|change| change.path == "/children/1" && change.kind == TreeChangeKind::Removed),
        "{changes:?}"
    );
    let tree = serde_json::json!({"type":"document","astVersion":"3.0",
        "extensions":[{"name":"ex.opaque","version":"1","required":false,"slots":[]}],
        "children":[{"type":"paragraph","data":{"ex.opaque":{"items":[1,2]}},
            "children":[{"type":"text","value":"a"}]}]});
    let original = api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default()).unwrap();
    let mut modified_tree = tree;
    modified_tree["children"][0]["data"]["ex.opaque"]["items"] = serde_json::json!([2, 1]);
    let updated =
        api::decode_tree(&modified_tree.to_string(), &api::TreeReadOptions::default()).unwrap();
    let field_changes =
        summarize_tree_changes(&original, &updated, &carve::api::TreeReadOptions::default())
            .unwrap();
    assert_eq!(field_changes.len(), 1, "{field_changes:?}");
    assert_eq!(field_changes[0].kind, TreeChangeKind::Changed);
    assert_eq!(field_changes[0].path, "/children/0");
    assert_eq!(field_changes[0].field.as_deref(), Some("data"));
}

#[test]
fn reorder_with_insertion_reports_surviving_siblings() {
    let before = api::parse("a\n\nb\n", &ParseOptions::default()).unwrap();
    let after = api::parse("b\n\na\n\nc\n", &ParseOptions::default()).unwrap();
    let changes = serde_json::to_value(
        summarize_tree_changes(&before, &after, &carve::api::TreeReadOptions::default()).unwrap(),
    )
    .unwrap();
    assert_eq!(
        changes,
        serde_json::json!([
            {"kind":"moved","path":"/children/1","beforePath":"/children/0","afterPath":"/children/1",
             "nodeType":"paragraph"},
            {"kind":"added","path":"/children/2","nodeType":"paragraph"}
        ])
    );
}

#[test]
fn cross_parent_move_is_reported_when_parents_swap_places() {
    let quote = |id: &str, texts: &[&str]| {
        let children: Vec<_> = texts
            .iter()
            .map(|text| serde_json::json!({"type":"paragraph","children":[{"type":"text","value":text}]}))
            .collect();
        serde_json::json!({"type":"block_quote","id":id,"children":children})
    };
    let wrap = |children| {
        let value = serde_json::json!({"type":"document","astVersion":"3.0",
                "children":children});
        api::decode_tree(&value.to_string(), &api::TreeReadOptions::default()).unwrap()
    };
    let before = wrap(vec![quote("q0", &["a"]), quote("q1", &["b"])]);
    let after = wrap(vec![quote("q1", &["b", "a"]), quote("q0", &[])]);
    let changes = serde_json::to_value(
        summarize_tree_changes(&before, &after, &carve::api::TreeReadOptions::default()).unwrap(),
    )
    .unwrap();
    assert_eq!(
        changes,
        serde_json::json!([
            {"kind":"moved","path":"/children/0/children/1","beforePath":"/children/0/children/0",
             "afterPath":"/children/0/children/1","nodeType":"paragraph"},
            {"kind":"moved","path":"/children/1","beforePath":"/children/0","afterPath":"/children/1",
             "nodeType":"block_quote"}
        ])
    );
}

#[test]
fn moved_paragraph_between_unidentified_lists_keeps_paths_per_tree() {
    let before = api::parse("> a\n>\n> b\n\n> c\n", &ParseOptions::default()).unwrap();
    let after = api::parse("> b\n\n> c\n>\n> a\n", &ParseOptions::default()).unwrap();
    let changes =
        summarize_tree_changes(&before, &after, &carve::api::TreeReadOptions::default()).unwrap();
    let removed: Vec<_> = changes
        .iter()
        .filter(|change| change.kind == TreeChangeKind::Removed)
        .collect();
    assert!(
        removed
            .iter()
            .all(|change| change.path.starts_with("/children/0/")),
        "a removal names its earlier-tree path: {changes:?}"
    );
}
