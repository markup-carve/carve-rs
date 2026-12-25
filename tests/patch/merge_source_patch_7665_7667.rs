use carve::api::{self, MergeConflictReason, MergeResult, ParseOptions, SourcePatchResult};

fn tree(source: &str) -> api::Tree {
    api::parse(source, &ParseOptions::default()).expect("valid source")
}

fn merged_source(base: &str, ours: &str, theirs: &str) -> String {
    let result = api::merge_tree(
        &tree(base),
        &tree(ours),
        &tree(theirs),
        &api::TreeReadOptions::default(),
    )
    .expect("merge call");
    let MergeResult::Merged(tree) = result else {
        panic!("expected merged: {result:?}")
    };
    api::Carve::default()
        .write(&tree, &api::WriteOptions::default())
        .expect("write")
}

#[test]
fn merge_one_sided_and_concurrent_insertions() {
    assert_eq!(merged_source("a\n", "b\n", "a\n"), "b\n");
    assert_eq!(
        merged_source("a\n", "a\n\nb\n", "a\n\nc\n"),
        "a\n\nb\n\nc\n"
    );
}

#[test]
fn merge_independent_nodes_and_conflicting_text() {
    assert_eq!(
        merged_source(
            "# Old\n\nSee [docs](/a).\n",
            "# New\n\nSee [docs](/a).\n",
            "# Old\n\nSee [docs](/b).\n"
        ),
        "= New\n\nSee [docs](/b).\n"
    );
    let result = api::merge_tree(
        &tree("a\n"),
        &tree("b\n"),
        &tree("c\n"),
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    assert!(matches!(result, MergeResult::Conflicted(conflicts)
        if conflicts.iter().any(|c| c.reason == MergeConflictReason::BothChanged)));
}

#[test]
fn source_patch_is_bound_to_source_and_keeps_other_lines() {
    let source = b"a\n\nb\n";
    let snapshot = api::SourceSnapshot::parse(source, &ParseOptions::default()).unwrap();
    let result = api::create_source_patch(
        &snapshot,
        &tree("A\n\nB\n"),
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    let SourcePatchResult::Ready { patch, .. } = result else {
        panic!("not ready: {result:?}")
    };
    assert_eq!(patch.edits.len(), 2);
    assert_eq!(
        api::apply_source_patch(source, &patch).unwrap(),
        b"A\n\nB\n"
    );
    assert_eq!(
        api::apply_source_patch(b"x\n\nb\n", &patch)
            .unwrap_err()
            .path(),
        Some("")
    );
}

#[test]
fn source_patch_refuses_bad_version_and_utf8_split() {
    let source = "ä\n";
    let mut patch = api::SourcePatch {
        version: 1,
        source_fingerprint: api::source_fingerprint(source.as_bytes()),
        source_bytes: source.len(),
        target_tree_fingerprint: api::tree_fingerprint(&tree("b\n")),
        edits: vec![],
    };
    assert_eq!(
        api::apply_source_patch(source, &patch).unwrap_err().path(),
        Some("/version")
    );
    patch.version = 2;
    patch.source_fingerprint.clear();
    assert_eq!(
        api::apply_source_patch(source, &patch).unwrap_err().path(),
        Some("/sourceFingerprint")
    );
    patch.source_fingerprint = api::source_fingerprint(source.as_bytes());
    patch.target_tree_fingerprint.clear();
    assert_eq!(
        api::apply_source_patch(source, &patch).unwrap_err().path(),
        Some("/targetTreeFingerprint")
    );
    patch.target_tree_fingerprint = api::tree_fingerprint(&tree("b\n"));
    patch.edits.push(api::SourceEdit {
        start_offset: 1,
        end_offset: 2,
        replacement: "a".into(),
    });
    assert_eq!(
        api::apply_source_patch(source, &patch).unwrap_err().path(),
        Some("/edits/0/startOffset")
    );
}

#[test]
fn source_snapshot_checks_layout_and_readback_ignores_host_identity() {
    let source = b"a\n\nb\n";
    let mut parsed = api::parse_with_layout(source.as_slice(), &ParseOptions::default()).unwrap();
    parsed.tree = with_second_paragraph_id(&parsed.tree);
    let snapshot =
        api::SourceSnapshot::from_parts(source, parsed, &ParseOptions::default()).unwrap();
    let mut no_positions = ParseOptions::default();
    no_positions.positions = false;
    let target = with_second_paragraph_id(&api::parse("A\n\nb\n", &no_positions).unwrap());
    let expected_fingerprint = api::tree_fingerprint(&target);
    let result =
        api::create_source_patch(&snapshot, &target, &api::TreeReadOptions::default()).unwrap();
    let SourcePatchResult::Ready { patch, .. } = result else {
        panic!("{result:?}")
    };
    assert_eq!(patch.target_tree_fingerprint, expected_fingerprint);
    assert_eq!(
        api::apply_source_patch(source, &patch).unwrap(),
        b"A\n\nb\n"
    );

    let wrong = api::parse_with_layout(b"a\n\nb\n".as_slice(), &ParseOptions::default()).unwrap();
    let mut record = wrong.layout.into_value();
    record["sourceFingerprint"] = serde_json::json!("bad");
    let mut opts = api::WriteOptions::default();
    opts.layout = Some(api::SourceLayout::from(record));
    assert!(matches!(
        api::Carve::new().write(&wrong.tree, &opts),
        Err(api::Error::Layout { .. })
    ));
}

fn with_second_paragraph_id(tree: &api::Tree) -> api::Tree {
    with_paragraph_id(tree, 1, "p-1")
}

fn with_paragraph_id(tree: &api::Tree, index: usize, id: &str) -> api::Tree {
    api::apply_patch(
        tree,
        &api::JsonPatch::from_value(serde_json::Value::Array(vec![
            serde_json::json!({"op":"add","path":format!("/children/{index}/id"),"value":id}),
        ]))
        .unwrap(),
        &api::PatchOptions::default(),
    )
    .unwrap()
}

#[test]
fn merge_moves_by_host_id_and_refuses_ambiguous_duplicates() {
    let base = with_paragraph_id(&tree("a\n\nb\n"), 1, "n");
    let ours = with_paragraph_id(&tree("b\n\na\n"), 0, "n");
    let theirs = with_paragraph_id(&tree("a\n\nb changed\n"), 1, "n");
    let merged = api::merge_tree(&base, &ours, &theirs, &api::TreeReadOptions::default()).unwrap();
    let MergeResult::Merged(merged_tree) = merged else {
        panic!("{merged:?}")
    };
    assert_eq!(
        api::Carve::default()
            .write(&merged_tree, &api::WriteOptions::default())
            .unwrap(),
        "b changed\n\na\n"
    );

    let duplicate = api::merge_tree(
        &tree("a\n\na\n"),
        &tree("b\n\na\n"),
        &tree("a\n\nc\n"),
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    assert!(matches!(duplicate, MergeResult::Conflicted(conflicts)
        if conflicts.iter().any(|c| c.reason == MergeConflictReason::ConcurrentSequenceEdit)));
}

#[test]
fn merge_conflicts_locate_surviving_nodes_in_each_revision() {
    let result = api::merge_tree(
        &tree("a\n"),
        &tree("b\n"),
        &tree("c\n"),
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    let MergeResult::Conflicted(conflicts) = result else {
        panic!("expected a conflicting text edit")
    };
    assert!(conflicts.iter().any(|conflict| {
        conflict.ours_path.as_deref() == Some("/children/0/children/0")
            && conflict.theirs_path.as_deref() == Some("/children/0/children/0")
    }));

    let base = with_paragraph_id(&tree("a\n\nb\n"), 1, "n");
    let ours = with_paragraph_id(&tree("bX\n\na\n"), 0, "n");
    let theirs = with_paragraph_id(&tree("a\n\nbY\n"), 1, "n");
    let result = api::merge_tree(&base, &ours, &theirs, &api::TreeReadOptions::default()).unwrap();
    let MergeResult::Conflicted(conflicts) = result else {
        panic!("expected a conflicting moved-node edit")
    };
    assert!(conflicts.iter().any(|conflict| {
        conflict.ours_path.as_deref() == Some("/children/0/children/0")
            && conflict.theirs_path.as_deref() == Some("/children/1/children/0")
    }));
}

#[test]
fn merge_new_identity_collision_and_delete_edit() {
    let ours = with_paragraph_id(&tree("a\n\nb\n"), 1, "n");
    let theirs = with_paragraph_id(&tree("a\n\nc\n"), 1, "n");
    let collision = api::merge_tree(
        &tree("a\n"),
        &ours,
        &theirs,
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    assert!(matches!(collision, MergeResult::Conflicted(conflicts)
        if conflicts.iter().any(|c| c.reason == MergeConflictReason::IdentityCollision)));
    let deleted = api::merge_tree(
        &tree("a\n\nb\n"),
        &tree("a\n"),
        &tree("a\n\nb changed\n"),
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    assert!(matches!(deleted, MergeResult::Conflicted(conflicts)
        if conflicts.iter().any(|c| c.reason == MergeConflictReason::DeleteEdit
            && c.path == "/children/1")));
}

#[test]
fn merge_move_against_delete_conflicts() {
    let result = api::merge_tree(
        &tree("a\n\nb\n"),
        &tree("b\n\na\n"),
        &tree("a\n"),
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    assert!(matches!(result, MergeResult::Conflicted(conflicts)
        if conflicts.iter().any(|c| c.reason == MergeConflictReason::DeleteEdit
            && c.path == "/children/1")));
}

#[test]
fn merge_reordered_delete_against_edit_conflicts() {
    let result = api::merge_tree(
        &tree("a\n\nb\n\nc\n"),
        &tree("c\n\na\n"),
        &tree("a\n\nb edited\n\nc\n"),
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    assert!(matches!(result, MergeResult::Conflicted(conflicts)
        if conflicts.iter().any(|c| c.reason == MergeConflictReason::DeleteEdit
            && c.path == "/children/1")));
}

#[test]
fn merge_refuses_ambiguous_edit_and_insert_across_a_deletion() {
    let result = api::merge_tree(
        &tree("a\n\nb\n\nc\n"),
        &tree("a\n\nc\n"),
        &tree("a\n\nbX\n\nx\n\nc\n"),
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    assert!(matches!(result, MergeResult::Conflicted(conflicts)
        if conflicts.iter().any(|c| c.reason == MergeConflictReason::ConcurrentSequenceEdit
            && c.path == "/children/1")));
}

#[test]
fn merge_conflicting_optional_field_additions_are_both_changed() {
    let base = tree("a\n");
    let ours = api::apply_patch(
        &base,
        &api::JsonPatch::from_value(serde_json::Value::Array(vec![
            serde_json::json!({"op":"add","path":"/children/0/attrs","value":{"id":"ours"}}),
        ]))
        .unwrap(),
        &api::PatchOptions::default(),
    )
    .unwrap();
    let theirs = api::apply_patch(
        &base,
        &api::JsonPatch::from_value(serde_json::Value::Array(vec![
            serde_json::json!({"op":"add","path":"/children/0/attrs","value":{"id":"theirs"}}),
        ]))
        .unwrap(),
        &api::PatchOptions::default(),
    )
    .unwrap();
    let result = api::merge_tree(&base, &ours, &theirs, &api::TreeReadOptions::default()).unwrap();
    assert!(matches!(result, MergeResult::Conflicted(conflicts)
        if conflicts.iter().any(|c| c.reason == MergeConflictReason::BothChanged
            && c.path == "/children/0/attrs")));
}

#[test]
fn merge_edits_against_insertion_with_changed_array_length() {
    assert_eq!(
        merged_source("a\n\nb\n", "A\n\nb\n\nc\n", "x\n\na\n\nb\n"),
        "x\n\nA\n\nb\n\nc\n"
    );
}

#[test]
fn merge_untouched_duplicate_siblings_allow_other_independent_edits() {
    assert_eq!(
        merged_source(
            "a\n\na\n\nb\n\nc\n",
            "a\n\na\n\nB\n\nc\n",
            "a\n\na\n\nb\n\nC\n",
        ),
        "a\n\na\n\nB\n\nC\n"
    );
}

#[test]
fn merge_identity_collision_across_gaps_has_specific_reason() {
    let ours = with_paragraph_id(&tree("b\n\na\n"), 0, "n");
    let theirs = with_paragraph_id(&tree("a\n\nc\n"), 1, "n");
    let result = api::merge_tree(
        &tree("a\n"),
        &ours,
        &theirs,
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    assert!(matches!(result, MergeResult::Conflicted(conflicts)
        if conflicts.iter().any(|c| c.reason == MergeConflictReason::IdentityCollision)));
}

#[test]
fn merge_identity_collision_across_independent_node_edits_is_typed() {
    let base = tree("a\n\nb\n");
    let ours = with_paragraph_id(&base, 0, "shared");
    let theirs = with_paragraph_id(&base, 1, "shared");
    let result = api::merge_tree(&base, &ours, &theirs, &api::TreeReadOptions::default()).unwrap();
    assert!(matches!(result, MergeResult::Conflicted(conflicts)
        if conflicts.iter().any(|conflict| conflict.reason == MergeConflictReason::IdentityCollision)));
}

#[test]
fn merge_shared_gap_identity_once_alongside_other_insertions() {
    let base = tree("a\n");
    let ours = with_paragraph_id(&tree("a\n\nb\n\nc\n"), 1, "shared");
    let theirs = with_paragraph_id(&tree("a\n\nb\n\nd\n"), 1, "shared");
    let merged = api::merge_tree(&base, &ours, &theirs, &api::TreeReadOptions::default()).unwrap();
    let MergeResult::Merged(merged_tree) = merged else {
        panic!("expected compatible gap insertions: {merged:?}")
    };
    assert_eq!(
        api::Carve::default()
            .write(&merged_tree, &api::WriteOptions::default())
            .unwrap(),
        "a\n\nb\n\nc\n\nd\n"
    );

    let ours = with_paragraph_id(&tree("a\n\nb\n"), 1, "shared");
    let theirs = with_paragraph_id(&tree("a\n\nc\n\nb\n"), 2, "shared");
    let merged = api::merge_tree(&base, &ours, &theirs, &api::TreeReadOptions::default()).unwrap();
    let MergeResult::Merged(merged_tree) = merged else {
        panic!("expected their insertion before shared identity: {merged:?}")
    };
    assert_eq!(
        api::Carve::default()
            .write(&merged_tree, &api::WriteOptions::default())
            .unwrap(),
        "a\n\nc\n\nb\n"
    );
}

#[test]
fn merge_preserves_opaque_extension_data_named_like_geometry() {
    let value = serde_json::json!({"type":"document","astVersion":"3.0",
        "extensions":[{"name":"ex.opaque","version":"1","required":false,"slots":[]}],
        "children":[{"type":"paragraph","data":{"ex.opaque":{
            "pos":"kept","segments":[1,2],"srcByteLength":7}},
            "children":[{"type":"text","value":"a"}]}]});
    let source = api::decode_tree(&value.to_string(), &api::TreeReadOptions::default()).unwrap();
    let result =
        api::merge_tree(&source, &source, &source, &api::TreeReadOptions::default()).unwrap();
    let MergeResult::Merged(tree) = result else {
        panic!("{result:?}")
    };
    let encoded: serde_json::Value = serde_json::from_str(&api::encode_tree(&tree)).unwrap();
    assert_eq!(
        encoded["children"][0]["data"]["ex.opaque"],
        value["children"][0]["data"]["ex.opaque"]
    );
}

#[test]
fn merge_soft_break_removal_with_later_text_change() {
    let result = api::merge_tree(
        &tree("a\nb\n"),
        &tree("ab\n"),
        &tree("a\nc\n"),
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    let MergeResult::Merged(tree) = result else {
        panic!("{result:?}")
    };
    assert_eq!(
        api::Carve::default()
            .write(&tree, &api::WriteOptions::default())
            .unwrap(),
        "ac\n"
    );
}

#[test]
fn source_patch_preserves_unedited_crlf_and_bom() {
    for (source, target) in [
        (b"a\r\n\r\nb\r\n".as_slice(), b"a\r\n\r\nB\r\n".as_slice()),
        (
            b"\xef\xbb\xbfa\n\nb\n".as_slice(),
            b"\xef\xbb\xbfa\n\nB\n".as_slice(),
        ),
    ] {
        let snapshot = api::SourceSnapshot::parse(source, &ParseOptions::default()).unwrap();
        let target_tree = api::parse(target, &ParseOptions::default()).unwrap();
        let result =
            api::create_source_patch(&snapshot, &target_tree, &api::TreeReadOptions::default())
                .unwrap();
        let SourcePatchResult::Ready { patch, .. } = result else {
            panic!("{result:?}")
        };
        assert_eq!(api::apply_source_patch(source, &patch).unwrap(), target);
        assert!(
            patch
                .edits
                .iter()
                .all(|edit| edit.start_offset >= source.len() / 2)
        );
    }
}

#[test]
fn source_patch_preserves_unedited_blocks_and_table_rows() {
    let pairs = [
        ("* first\n\n%% note\n\nb\n", "* first\n\n%% note\n\nB\n"),
        (
            "|= Name |= Qty |\n| Apples | 3 |\n| Pears | 2 |\n",
            "|= Name |= Qty |\n| Apples | 4 |\n| Pears | 2 |\n",
        ),
    ];
    for (source, target) in pairs {
        let snapshot =
            api::SourceSnapshot::parse(source.as_bytes(), &ParseOptions::default()).unwrap();
        let target_tree = api::parse(target, &ParseOptions::default()).unwrap();
        let result =
            api::create_source_patch(&snapshot, &target_tree, &api::TreeReadOptions::default())
                .unwrap();
        let SourcePatchResult::Ready { patch, .. } = result else {
            panic!("{result:?}")
        };
        assert_eq!(api::apply_source_patch(source, &patch).unwrap(), target);
    }
}

#[test]
fn format_source_patch_fingerprints_the_enabled_extension_tree() {
    let source = ":::: tabs\n::: tab \"A\"\nx\n:::\n::::\n";
    let mut options = api::FormatOptions::default();
    options
        .extensions
        .push("carve.tabs".parse().expect("catalog extension"));
    let result = api::format_source_patch(source.as_bytes(), &options).unwrap();
    let SourcePatchResult::Ready { patch, .. } = result else {
        panic!("tabs formatter patch: {result:?}")
    };
    let formatted = api::apply_source_patch(source, &patch).unwrap();
    let mut host = api::Carve::default();
    host.enable_standard(
        "carve.tabs".parse().expect("standard extension name"),
        carve::api::StandardOptions::new(),
    )
    .unwrap();
    let tree = host
        .parse(formatted.as_str(), &ParseOptions::default())
        .unwrap();
    assert_eq!(patch.target_tree_fingerprint, api::tree_fingerprint(&tree));
}

#[test]
fn source_patch_inserts_into_an_empty_document() {
    let snapshot = api::SourceSnapshot::parse(b"", &ParseOptions::default()).unwrap();
    let target = api::parse("a\n", &ParseOptions::default()).unwrap();
    let result =
        api::create_source_patch(&snapshot, &target, &api::TreeReadOptions::default()).unwrap();
    let SourcePatchResult::Ready { patch, .. } = result else {
        panic!("empty source insertion: {result:?}")
    };
    assert_eq!(api::apply_source_patch("", &patch).unwrap(), "a\n");
}

#[test]
fn source_patch_inserts_a_root_block_without_rewriting_its_neighbor() {
    let source = "a\n";
    let target = tree("a\n\nb\n");
    let snapshot = api::SourceSnapshot::parse(source.as_bytes(), &ParseOptions::default()).unwrap();
    let result =
        api::create_source_patch(&snapshot, &target, &api::TreeReadOptions::default()).unwrap();
    let SourcePatchResult::Ready { patch, .. } = result else {
        panic!("{result:?}")
    };
    assert_eq!(api::apply_source_patch(source, &patch).unwrap(), "a\n\nb\n");
    assert_eq!(patch.edits.len(), 1);
    assert_eq!(patch.edits[0].start_offset, source.len());
}

#[test]
fn source_patch_keeps_authored_marker_inside_changed_container() {
    let source = "* old\n";
    let target = "* new\n";
    let snapshot = api::SourceSnapshot::parse(source.as_bytes(), &ParseOptions::default()).unwrap();
    let target_tree = api::parse(target, &ParseOptions::default()).unwrap();
    let result =
        api::create_source_patch(&snapshot, &target_tree, &api::TreeReadOptions::default())
            .unwrap();
    let SourcePatchResult::Ready { patch, .. } = result else {
        panic!("{result:?}")
    };
    assert_eq!(api::apply_source_patch(source, &patch).unwrap(), target);
    assert!(patch.edits.iter().all(|edit| edit.start_offset > 0));
}

#[test]
fn source_patch_verifies_references_and_container_context() {
    for (source, target) in [
        (
            "[guide]: /a\n\nSee [guide][].\n",
            "[guide]: /b\n\nSee [guide][].\n",
        ),
        ("- parent\n  - child\n", "- parent\n  - changed\n"),
    ] {
        let snapshot =
            api::SourceSnapshot::parse(source.as_bytes(), &ParseOptions::default()).unwrap();
        let target_tree = api::parse(target, &ParseOptions::default()).unwrap();
        let result =
            api::create_source_patch(&snapshot, &target_tree, &api::TreeReadOptions::default())
                .unwrap();
        let SourcePatchResult::Ready { patch, .. } = result else {
            panic!("{result:?}")
        };
        assert_eq!(api::apply_source_patch(source, &patch).unwrap(), target);
    }
}

#[test]
fn source_patch_escapes_literal_openers_or_refuses_unspellable_fields() {
    let source = "plain\n";
    let snapshot = api::SourceSnapshot::parse(source.as_bytes(), &ParseOptions::default()).unwrap();
    let mut options = ParseOptions::default();
    options.positions = false;
    let plain = api::parse(source, &options).unwrap();
    let literal = api::apply_patch(
        &plain,
        &api::JsonPatch::from_value(serde_json::Value::Array(vec![
            serde_json::json!({"op":"replace", "path":"/children/0/children/0/value",
            "value":"*literal*"}),
        ]))
        .unwrap(),
        &api::PatchOptions::default(),
    )
    .unwrap();
    let result =
        api::create_source_patch(&snapshot, &literal, &api::TreeReadOptions::default()).unwrap();
    let SourcePatchResult::Ready { patch, .. } = result else {
        panic!("{result:?}")
    };
    let applied = api::apply_source_patch(source, &patch).unwrap();
    assert!(applied.contains("\\*literal"), "{applied:?}");

    let unspellable = api::apply_patch(
        &plain,
        &api::JsonPatch::from_value(serde_json::Value::Array(vec![
            serde_json::json!({"op":"add", "path":"/children/0/children/0/lang", "value":"de"}),
        ]))
        .unwrap(),
        &api::PatchOptions::default(),
    )
    .unwrap();
    let result =
        api::create_source_patch(&snapshot, &unspellable, &api::TreeReadOptions::default())
            .unwrap();
    assert!(
        matches!(result, SourcePatchResult::Unresolved { diagnostics }
        if diagnostics.iter().any(|d| d.code == "field-unspellable"
            || d.code == "structure-unspellable"))
    );
}

#[test]
fn json_boundary_exposes_typed_merge_and_source_patches() {
    let node = |value: &str| {
        serde_json::json!({"type":"document","astVersion":"3.0",
        "children":[{"type":"paragraph","children":[{"type":"text","value":value}]}]})
    };
    let request = serde_json::json!({"call":"mergeTree","base":node("a"),
        "ours":node("b"),"theirs":node("a")});
    let result = api::json::call(&request.to_string());
    assert!(result.contains("\"status\":\"merged\""), "{result}");
    assert!(result.contains("\"value\":\"b\""), "{result}");

    let source = "a\n";
    let patch = api::SourcePatch {
        version: 2,
        source_fingerprint: api::source_fingerprint(source.as_bytes()),
        source_bytes: source.len(),
        target_tree_fingerprint: api::tree_fingerprint(&tree("b\n")),
        edits: vec![api::SourceEdit {
            start_offset: 0,
            end_offset: 1,
            replacement: "b".into(),
        }],
    };
    let result = api::json::call(
        &serde_json::json!({"call":"applySourcePatch",
        "source":source,"patch":patch})
        .to_string(),
    );
    assert_eq!(result, "{\"ok\":{\"source\":\"b\\n\"}}");
    let result = api::json::call(
        &serde_json::json!({"call":"formatSourcePatch",
        "source":"a"})
        .to_string(),
    );
    assert!(result.contains("\"status\":\"ready\""), "{result}");

    let parsed = api::parse_with_layout("a\n", &ParseOptions::default()).unwrap();
    let request = format!(
        "{{\"call\":\"createSourcePatch\",\"snapshot\":{{\"source\":{},\"tree\":{},\"layout\":{}}},\"targetTree\":{}}}",
        serde_json::to_string("a\n").unwrap(),
        api::encode_tree(&parsed.tree),
        parsed.layout.to_json(),
        api::encode_tree(&tree("b\n"))
    );
    let result = api::json::call(&request);
    assert!(result.contains("\"status\":\"ready\""), "{result}");
}
