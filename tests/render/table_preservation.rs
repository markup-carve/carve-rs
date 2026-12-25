use carve::api::{
    self, Error, ParseOptions, PreservationTarget, RenderOptions, TableFeature,
    TablePreservationOptions,
};

#[test]
fn empty_document_is_incomplete_for_all_targets() {
    let tree = api::parse("", &ParseOptions::default()).unwrap();
    for target in [
        PreservationTarget::Html,
        PreservationTarget::Markdown,
        PreservationTarget::Plain,
        PreservationTarget::Ansi,
    ] {
        let report =
            api::assess_table_preservation(&tree, target, TablePreservationOptions::default())
                .unwrap();
        assert_eq!(report.total_diagnostics, 0);
        assert!(!report.complete);
        assert_eq!(report.checked, TableFeature::ALL);
        assert_eq!(report.unchecked.len(), 4);
    }
}

#[test]
fn basic_header_table_survives_html() {
    let tree = api::parse(
        "|= Name |= Qty |\n| Apples | 3 |\n",
        &ParseOptions::default(),
    )
    .unwrap();
    let report = api::assess_table_preservation(
        &tree,
        PreservationTarget::Html,
        TablePreservationOptions::default(),
    )
    .unwrap();
    assert_eq!(report.total_diagnostics, 0);
    let combined = api::render_with_table_preservation(
        &tree,
        PreservationTarget::Html,
        TablePreservationOptions::default(),
    )
    .unwrap();
    let rendered = api::render_tree_with_diagnostics(&tree, &RenderOptions::default()).unwrap();
    assert_eq!(combined.output, rendered.html);
    assert_eq!(combined.diagnostics, rendered.diagnostics);
    let from_source = api::render_with_table_preservation(
        "|= Name |= Qty |\n| Apples | 3 |\n",
        PreservationTarget::Html,
        TablePreservationOptions::default(),
    )
    .unwrap();
    assert_eq!(from_source.output, combined.output);
}

#[test]
fn strict_loss_refuses_even_with_zero_detail_cap() {
    let tree = api::parse(
        "|= Name |= Qty |\n| Apples | 3 |\n",
        &ParseOptions::default(),
    )
    .unwrap();
    let mut options = TablePreservationOptions::default();
    options.max_diagnostics = 0;
    options.strict_preservation = true;
    let result = api::assess_table_preservation(&tree, PreservationTarget::Plain, options);
    match result {
        Err(Error::Preservation { report, .. }) => {
            assert!(report.total_diagnostics > 0);
            assert!(report.diagnostics.is_empty());
            assert!(report.truncated);
        }
        other => panic!("expected strict refusal: {other:?}"),
    }
}

#[test]
fn column_width_and_short_caption_follow_target_matrix() {
    let parsed = api::parse(
        "|= Name |= Qty |\n| Apples | 3 |\n",
        &ParseOptions::default(),
    )
    .unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
    value["children"][0]["columns"][0]["width"] = serde_json::json!(0.25);
    value["children"][0]["caption"] = serde_json::json!({"type":"caption",
        "children":[{"type":"paragraph","children":[{"type":"text","value":"Long"}]}],
        "short":[{"type":"text","value":"Short"}]});
    let tree = api::decode_tree(&value.to_string(), &api::TreeReadOptions::default()).unwrap();
    let html = api::assess_table_preservation(
        &tree,
        PreservationTarget::Html,
        TablePreservationOptions::default(),
    )
    .unwrap();
    assert!(
        html.diagnostics
            .iter()
            .any(|entry| entry.field == TableFeature::CaptionShort)
    );
    assert!(
        !html
            .diagnostics
            .iter()
            .any(|entry| entry.field == TableFeature::ColumnWidth)
    );
    let markdown = api::assess_table_preservation(
        &tree,
        PreservationTarget::Markdown,
        TablePreservationOptions::default(),
    )
    .unwrap();
    assert!(
        markdown
            .diagnostics
            .iter()
            .any(|entry| entry.field == TableFeature::CaptionAssociation)
    );
    assert!(
        markdown
            .diagnostics
            .iter()
            .any(|entry| entry.field == TableFeature::ColumnWidth)
    );
}

#[test]
fn imported_span_is_a_markdown_loss_but_html_preserves_it() {
    let imported = api::import_document(
        "<table><tr><th>A</th><th>B</th></tr><tr><td colspan=\"2\">wide</td></tr></table>",
        &api::ImportOptions::default(),
    )
    .unwrap();
    let html = api::assess_table_preservation(
        &imported.tree,
        PreservationTarget::Html,
        TablePreservationOptions::default(),
    )
    .unwrap();
    assert!(
        !html
            .diagnostics
            .iter()
            .any(|entry| entry.field == TableFeature::CellSpan)
    );
    let markdown = api::assess_table_preservation(
        &imported.tree,
        PreservationTarget::Markdown,
        TablePreservationOptions::default(),
    )
    .unwrap();
    assert!(
        markdown
            .diagnostics
            .iter()
            .any(|entry| entry.field == TableFeature::CellSpan)
    );
    assert!(
        markdown
            .diagnostics
            .iter()
            .any(|entry| entry.path.contains("/children/"))
    );
}

#[test]
fn json_call_keeps_render_options_and_strict_report() {
    let response: serde_json::Value = serde_json::from_str(&api::json::call(
        r#"{"call":"renderWithTablePreservation","source":"a -- b","target":"html","options":{"smartTypography":false}}"#,
    )).unwrap();
    assert!(response.get("error").is_none(), "{response}");
    assert!(response["ok"]["output"].as_str().unwrap().contains("--"));
    let response: serde_json::Value = serde_json::from_str(&api::json::call(
        r#"{"call":"assessTablePreservation","target":"plain","tree":{"type":"document","astVersion":"3.0","children":[{"type":"table","columns":[{"type":"table_column","width":0.25}],"children":[{"type":"table_body","children":[{"type":"table_row","children":[{"type":"table_cell","header":false,"children":[{"type":"cell_paragraph","children":[{"type":"text","value":"x"}]}]}]}]}]}]},"options":{"strictPreservation":true,"maxDiagnostics":0}}"#,
    )).unwrap();
    assert_eq!(response["error"]["name"], "CarvePreservationError");
    assert!(
        response["error"]["report"]["totalDiagnostics"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert_eq!(
        response["error"]["report"]["diagnostics"],
        serde_json::json!([])
    );
}

#[test]
fn tables_inside_extension_slots_are_assessed() {
    let parsed = api::parse("|= H |\n| x |\n", &ParseOptions::default()).unwrap();
    let value: serde_json::Value = serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
    let tree = serde_json::json!({
        "type": "document", "astVersion": "3.0",
        "extensions": [{"name": "ex.box", "version": "1", "required": false, "slots": ["body"]}],
        "children": [{"type": "block_extension", "name": "ex.box", "version": "1",
            "children": [], "slots": {"body": [value["children"][0].clone()]}, "fallback": []}]
    });
    let tree = api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default()).unwrap();
    let report = api::assess_table_preservation(
        &tree,
        PreservationTarget::Plain,
        TablePreservationOptions::default(),
    )
    .unwrap();
    assert!(report.total_diagnostics > 0);
    assert!(
        report
            .diagnostics
            .iter()
            .all(|finding| finding.path.starts_with("/children/0/slots/body/0"))
    );
}

#[test]
fn json_combined_call_keeps_registered_extensions() {
    let source = ":spoiler[inline]\n\n::: spoiler \"Hint\"\nAnswer.\n:::\n";
    let options = serde_json::json!({"extensions": ["carve.spoilerBlock"]});
    let render =
        serde_json::json!({"call":"renderWithDiagnostics", "source":source, "options":options});
    let combined = serde_json::json!({"call":"renderWithTablePreservation", "source":source,
        "target":"html", "options":options});
    let rendered: serde_json::Value =
        serde_json::from_str(&api::json::call(&render.to_string())).unwrap();
    let assessed: serde_json::Value =
        serde_json::from_str(&api::json::call(&combined.to_string())).unwrap();
    assert!(assessed.get("ok").is_some(), "{assessed}");
    assert_eq!(assessed["ok"]["output"], rendered["ok"]["html"]);
}

#[test]
fn json_combined_call_keeps_host_include_resolver() {
    let resolver: carve::include::Resolver =
        std::sync::Arc::new(|request: &carve::include::Request<'_>| {
            Ok(carve::api::IncludeAnswer::new(
                b"included text\n".to_vec(),
                request.path.to_string(),
            ))
        });
    let request = serde_json::json!({"call":"renderWithTablePreservation",
        "target":"html", "source":"{{ part.crv }}\n"});
    let reply: serde_json::Value = serde_json::from_str(&api::json::call_with_includes(
        &request.to_string(),
        carve::include::Includes::new(resolver),
    ))
    .unwrap();
    assert!(reply.get("ok").is_some(), "{reply}");
    assert!(
        reply["ok"]["output"]
            .as_str()
            .unwrap()
            .contains("included text"),
        "{reply}"
    );
}

#[test]
fn combined_call_keeps_source_parse_diagnostics() {
    let source = "{broken\n";
    let rendered = api::render_with_diagnostics(source, &RenderOptions::default()).unwrap();
    let combined = api::render_with_table_preservation(
        source,
        PreservationTarget::Html,
        TablePreservationOptions::default(),
    )
    .unwrap();
    assert_eq!(combined.output, rendered.html);
    assert_eq!(combined.diagnostics, rendered.diagnostics);
}

#[test]
fn plain_and_ansi_report_inherited_alignment() {
    let parsed = api::parse("|= H |\n| x |\n", &ParseOptions::default()).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
    value["children"][0]["columns"][0]["resolvedAlign"] = serde_json::json!("right");
    let tree = api::decode_tree(&value.to_string(), &api::TreeReadOptions::default()).unwrap();
    for target in [PreservationTarget::Plain, PreservationTarget::Ansi] {
        let report =
            api::assess_table_preservation(&tree, target, TablePreservationOptions::default())
                .unwrap();
        assert!(
            report
                .diagnostics
                .iter()
                .any(|entry| entry.field == TableFeature::CellAlignment)
        );
    }
}

#[test]
fn restrictive_html_profile_reports_flattened_table() {
    let tree = api::parse("|= H |\n| x |\n", &ParseOptions::default()).unwrap();
    let mut html = RenderOptions::default();
    html.profile = carve::options::Profile::Minimal;
    let mut options = TablePreservationOptions::default();
    options.html = Some(&html);
    let report = api::assess_table_preservation(&tree, PreservationTarget::Html, options).unwrap();
    assert!(
        report
            .diagnostics
            .iter()
            .any(|entry| entry.field == TableFeature::GroupPartition)
    );
}

#[test]
fn json_table_render_refuses_unread_export_options() {
    #[derive(serde::Deserialize)]
    struct ErrorDetail {
        name: String,
        option: String,
    }

    #[derive(serde::Deserialize)]
    struct ErrorReply {
        error: ErrorDetail,
    }

    let tree = serde_json::json!({"type":"document","astVersion":"3.0","children":[]});
    for target in ["plain", "ansi"] {
        let request = serde_json::json!({
            "call": "renderWithTablePreservation",
            "target": target,
            "tree": tree,
            "options": {"social": {"mentionUrl": "https://example.com/{name}"}}
        });
        let reply: ErrorReply =
            serde_json::from_str(&api::json::call(&request.to_string())).unwrap();
        assert_eq!(reply.error.name, "CarveOptionError", "{target}");
        assert_eq!(reply.error.option, "social", "{target}");
    }
}

#[test]
fn markdown_keeps_first_body_cell_alignment() {
    let parsed = api::parse("|= x |\n| y |\n", &ParseOptions::default()).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
    value["children"][0]["columns"][0]
        .as_object_mut()
        .unwrap()
        .remove("resolvedAlign");
    value["children"][0]["children"][0]["children"][0]["children"][0]["header"] =
        serde_json::json!(false);
    value["children"][0]["children"][0]["children"][0]["children"][0]["align"] =
        serde_json::json!("right");
    let tree = api::decode_tree(&value.to_string(), &api::TreeReadOptions::default()).unwrap();
    let report = api::assess_table_preservation(
        &tree,
        PreservationTarget::Markdown,
        TablePreservationOptions::default(),
    )
    .unwrap();
    assert!(
        !report
            .diagnostics
            .iter()
            .any(|entry| entry.field == TableFeature::CellAlignment)
    );
}

fn cell(text: &str, header: bool, extra: serde_json::Value) -> serde_json::Value {
    let mut cell = serde_json::json!({
        "type": "table_cell",
        "header": header,
        "children": [{"type": "cell_paragraph", "children": [{"type": "text", "value": text}]}],
    });
    if let (Some(cell), serde_json::Value::Object(extra)) = (cell.as_object_mut(), extra) {
        cell.extend(extra);
    }
    cell
}

fn spanned_table(
    head: Vec<Vec<serde_json::Value>>,
    body: Vec<Vec<serde_json::Value>>,
) -> api::Tree {
    let rows = |rows: Vec<Vec<serde_json::Value>>| {
        rows.into_iter()
            .map(|cells| serde_json::json!({"type": "table_row", "children": cells}))
            .collect::<Vec<_>>()
    };
    let tree = serde_json::json!({
        "type": "document",
        "astVersion": "3.0",
        "children": [{
            "type": "table",
            "columns": [{"type": "table_column"}, {"type": "table_column"}],
            "children": [
                {"type": "table_head", "children": rows(head)},
                {"type": "table_body", "children": rows(body)},
            ],
        }],
    });
    api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default()).unwrap()
}

fn alignment_paths(tree: &api::Tree, target: PreservationTarget) -> Vec<String> {
    api::assess_table_preservation(tree, target, TablePreservationOptions::default())
        .unwrap()
        .diagnostics
        .into_iter()
        .filter(|entry| entry.field == TableFeature::CellAlignment)
        .map(|entry| entry.path)
        .collect()
}

fn no_extra() -> serde_json::Value {
    serde_json::json!({})
}

/// carve#7707: an empty head row uses up a row of the span above it, so the
/// third row's mark belongs to column 0.
#[test]
fn head_mark_under_a_row_span_with_an_empty_row() {
    let tree = spanned_table(
        vec![
            vec![
                cell("H", true, serde_json::json!({"rowspan": 2})),
                cell("I", true, no_extra()),
            ],
            vec![],
            vec![
                cell("J", true, serde_json::json!({"align": "right"})),
                cell("K", true, no_extra()),
            ],
        ],
        vec![vec![
            cell("x", false, no_extra()),
            cell("y", false, no_extra()),
        ]],
    );
    for target in [PreservationTarget::Plain, PreservationTarget::Ansi] {
        assert_eq!(
            alignment_paths(&tree, target),
            [
                "/children/0/children/0/children/2/children/0",
                "/children/0/columns/0"
            ]
        );
    }
    assert!(alignment_paths(&tree, PreservationTarget::Markdown).is_empty());
    assert!(alignment_paths(&tree, PreservationTarget::Html).is_empty());
}

/// A span right of a row's last cell is used up by that row too.
#[test]
fn head_mark_beside_a_row_span_right_of_the_last_cell() {
    let tree = spanned_table(
        vec![
            vec![
                cell("A", true, no_extra()),
                cell("B", true, serde_json::json!({"rowspan": 2})),
            ],
            vec![cell("C", true, no_extra())],
            vec![
                cell("D", true, no_extra()),
                cell("E", true, serde_json::json!({"align": "center"})),
            ],
        ],
        vec![vec![
            cell("x", false, no_extra()),
            cell("y", false, no_extra()),
        ]],
    );
    assert_eq!(
        alignment_paths(&tree, PreservationTarget::Plain),
        [
            "/children/0/children/0/children/2/children/1",
            "/children/0/columns/1"
        ]
    );
    assert!(alignment_paths(&tree, PreservationTarget::Markdown).is_empty());
}

/// A head vertical mark is reported on its column for every export target.
#[test]
fn head_valign_is_reported_on_its_column() {
    let tree = spanned_table(
        vec![vec![
            cell("H", true, serde_json::json!({"valign": "top"})),
            cell("I", true, no_extra()),
        ]],
        vec![vec![
            cell("x", false, no_extra()),
            cell("y", false, no_extra()),
        ]],
    );
    for target in [
        PreservationTarget::Markdown,
        PreservationTarget::Plain,
        PreservationTarget::Ansi,
    ] {
        assert_eq!(
            alignment_paths(&tree, target),
            [
                "/children/0/children/0/children/0/children/0",
                "/children/0/columns/0"
            ]
        );
    }
    assert!(alignment_paths(&tree, PreservationTarget::Html).is_empty());
}
