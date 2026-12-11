//! carve-rs#5623: the fields and reason codes of the spec error table
//! (carve#7850, `data/errors.json`, C2-T-080) on the library errors.

use carve::api::{
    self, Error, ErrorCategory, ImportFormat, ImportLimitOption, ImportOptions, LayoutErrorReason,
    ParseOptions, PatchErrorReason, Profile, RenderOptions, SourcePatchErrorReason,
    TreeErrorReason,
};
use serde_json::json;

#[test]
fn input_error_names_its_profile_and_limit() {
    let mut options = RenderOptions::default();
    options.profile = Profile::Minimal;
    let err = api::render(&"a".repeat(10_001), &options).unwrap_err();
    assert!(matches!(
        err,
        Error::Input {
            profile: Profile::Minimal,
            limit: 10_000,
            ..
        }
    ));
    assert_eq!(err.category(), ErrorCategory::InputInvalid);
    assert_eq!(err.category().status(), 2);
}

#[test]
fn render_error_carries_the_loss_entries() {
    let mut options = RenderOptions::default();
    options.strict_losses = true;
    options.profile = Profile::Minimal;
    let err = api::render("# Heading", &options).unwrap_err();
    let Error::Render { diagnostics, .. } = &err else {
        panic!("{err:?}");
    };
    assert!(!diagnostics.is_empty());
    assert!(
        diagnostics
            .iter()
            .all(|e| e.channel == "render-loss" && e.severity == "error")
    );
    assert_eq!(err.category(), ErrorCategory::RenderLoss);
}

#[test]
fn tree_errors_carry_a_code_beside_their_path() {
    let cases = [
        (
            json!({"type": "paragraph", "children": []}),
            TreeErrorReason::NotATree,
        ),
        (
            json!({"type": "document", "astVersion": "9.0", "children": []}),
            TreeErrorReason::UnsupportedVersion,
        ),
        (
            json!({"type": "document", "astVersion": "3.0", "children": [{"type": "nope"}]}),
            TreeErrorReason::UnknownNodeType,
        ),
        (
            json!({"type": "document", "astVersion": "3.0",
                "children": [{"type": "paragraph", "children": [], "color": 1}]}),
            TreeErrorReason::UnknownField,
        ),
        (
            json!({"type": "document", "children": []}),
            TreeErrorReason::NotATree,
        ),
        (
            json!({"astVersion": "3.0", "extra": 1,
                "document": {"type": "document", "astVersion": "3.0", "children": []}}),
            TreeErrorReason::InvalidEnvelope,
        ),
    ];
    for (tree, want) in cases {
        let err =
            api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default()).unwrap_err();
        let Error::Tree(tree_error) = &err else {
            panic!("{err:?}");
        };
        assert_eq!(tree_error.reason, want, "{tree}: {err}");
        assert_eq!(err.reason(), Some(want.as_str()));
    }
    let err = api::decode_tree("[", &api::TreeReadOptions::default()).unwrap_err();
    assert_eq!(err.reason(), Some("json-syntax"));
    assert_eq!(err.path(), Some(""));
}

#[test]
fn patch_reasons_are_the_codes_of_c2_t_045() {
    let tree = api::parse("a\n", &ParseOptions::default()).unwrap();
    let refused = |patch: serde_json::Value| {
        api::apply_patch(
            &tree,
            &api::JsonPatch::from(patch.as_array().unwrap().clone()),
            &api::PatchOptions::default(),
        )
        .unwrap_err()
    };
    let err = refused(json!([{"op": "jump", "path": "/children"}]));
    assert!(matches!(
        err,
        Error::Patch {
            reason: PatchErrorReason::InvalidOperation,
            ..
        }
    ));
    assert_eq!(err.path(), Some("/0/op"));
    let err = refused(json!([{"op": "remove", "path": "/children/7"}]));
    assert!(matches!(
        err,
        Error::Patch {
            reason: PatchErrorReason::MissingMember,
            ..
        }
    ));
    let err = refused(json!([{"op": "test", "path": "/type", "value": "x"}]));
    assert!(matches!(
        err,
        Error::Patch {
            reason: PatchErrorReason::TestFailed,
            ..
        }
    ));
    let err = refused(json!([{"op": "replace", "path": "/children/0/type", "value": "x"}]));
    assert!(matches!(
        err,
        Error::Patch {
            reason: PatchErrorReason::ResultInvalid,
            ..
        }
    ));
}

#[test]
fn source_patch_reasons_follow_c2_t_068() {
    let source = b"ab\n";
    let patch = |edits: serde_json::Value| api::SourcePatch {
        version: 2,
        source_fingerprint: api::source_fingerprint(source),
        source_bytes: source.len(),
        target_tree_fingerprint: format!("sha256:{}", "0".repeat(64)),
        edits: serde_json::from_value(edits).unwrap(),
    };
    let reason = |p: &api::SourcePatch| match api::apply_source_patch(source, p).unwrap_err() {
        Error::SourcePatch { reason, path, .. } => (reason, path),
        other => panic!("{other:?}"),
    };
    let two_inserts = patch(json!([
        {"startOffset": 1, "endOffset": 1, "replacement": "x"},
        {"startOffset": 1, "endOffset": 1, "replacement": "y"}
    ]));
    assert_eq!(
        reason(&two_inserts),
        (
            SourcePatchErrorReason::AmbiguousInsertion,
            "/edits/1/startOffset".to_string()
        )
    );
    let past = patch(json!([{"startOffset": 0, "endOffset": 9, "replacement": ""}]));
    assert_eq!(reason(&past).0, SourcePatchErrorReason::OutOfBounds);
    let mut stale = patch(json!([]));
    stale.source_bytes = 2;
    assert_eq!(
        reason(&stale),
        (SourcePatchErrorReason::StaleSource, String::new())
    );
}

#[test]
fn layout_reasons_are_the_codes_of_c2_l_058() {
    // C2-W-001: the writer reads a supplied record.
    let mut opts = api::WriteOptions::default();
    opts.layout = Some(api::SourceLayout::from(json!({"version": 99})));
    let tree = api::parse("a\n", &carve::ParseOptions::default()).unwrap();
    let err = api::Carve::new().write(&tree, &opts).unwrap_err();
    assert!(matches!(err, Error::Layout { .. }), "{err:?}");
    assert!(err.reason().is_some());
    let reason = |e: &Error| match e {
        Error::Layout { reason, .. } => *reason,
        other => panic!("{other:?}"),
    };
    assert!(matches!(
        reason(&err),
        LayoutErrorReason::InvalidRecord | LayoutErrorReason::UnsupportedVersion
    ));
}

#[test]
fn import_limit_names_its_format_option_and_budget() {
    let mut options = ImportOptions::default();
    options.max_nodes = Some(1);
    let err = api::import_document("<p>a</p><p>b</p>", &options).unwrap_err();
    assert!(matches!(
        err,
        Error::ImportLimit {
            from: ImportFormat::Html,
            option: ImportLimitOption::MaxNodes,
            limit: 1,
            ..
        }
    ));
    assert_eq!(err.category(), "import-input-invalid");
}

#[test]
fn an_option_the_call_does_not_read_is_unread_option() {
    let answer = api::json::call(
        &json!({"call": "render", "source": "a", "options": {"alignTables": true}}).to_string(),
    );
    let answer: serde_json::Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(answer["error"]["name"], "CarveOptionError");
    assert_eq!(answer["error"]["option"], "alignTables");
    assert_eq!(answer["error"]["path"], "/alignTables");
    assert_eq!(answer["error"]["reason"], "unread-option");
}

#[test]
fn a_nested_option_path_escapes_its_key() {
    let answer = api::json::call(
        &json!({"call": "render", "source": "a", "options": {"social": {"x/y": "ok"}}}).to_string(),
    );
    let answer: serde_json::Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(answer["error"]["option"], "social");
    assert_eq!(answer["error"]["path"], "/social/x~1y");
}
