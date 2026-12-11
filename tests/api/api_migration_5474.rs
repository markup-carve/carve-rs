use carve::api::{
    self, Carve, ImportFormat, ImportLimitOption, ImportOptions, Includes, MigrateOptions,
    ParseOptions, RenderOptions,
};
use serde_json::json;
use std::sync::Arc;

#[test]
fn migration_returns_the_full_result_through_its_only_name() {
    let old = json!({"astVersion":"1.2","document":{
        "type":"document","astVersion":"1.2","children":[{
            "type":"paragraph","children":[{"type":"math","value":"x","label":"1"}]
        }]
    }});
    let result =
        api::migrate_tree(&old.to_string(), &MigrateOptions::default()).expect("valid API result");
    assert!(result.envelope.is_some());
    assert_eq!(result.diagnostics[0].code, "migration-loss");
    assert!(api::encode_tree(&result.tree).contains("\"astVersion\":\"3.0\""));
}

#[test]
fn parse_can_return_a_tree_without_positions() {
    let mut options = ParseOptions::default();
    let input = "= Title\n\n- first\n- second\n";
    let original = api::parse(input, &options).expect("valid API result");
    assert!(api::encode_tree(&original).contains("\"pos\""));
    options.positions = false;
    for parsed in [
        api::parse(input, &options),
        Carve::default().parse(input, &options),
    ] {
        let tree = parsed.expect("valid API result");
        assert!(!api::encode_tree(&tree).contains("\"pos\""));
        assert_eq!(
            api::render_tree(&tree, &RenderOptions::default()).expect("valid API result"),
            api::render_tree(&original, &RenderOptions::default()).expect("valid API result")
        );
    }
    let diagnosed = api::parse_with_diagnostics(input, &options).expect("valid API result");
    assert!(!api::encode_tree(&diagnosed.tree).contains("\"pos\""));
    let laid_out = api::parse_with_layout(input, &options).expect("valid API result");
    assert!(!api::encode_tree(&laid_out.tree).contains("\"pos\""));
    assert_eq!(laid_out.layout.as_value()["source"], input);
}

#[test]
fn one_import_options_value_controls_losses_and_budgets() {
    let html = "<p>a<wbr>b<wbr>c</p>";
    let mut options = ImportOptions::default();
    options.strict_losses = true;
    options
        .allow_losses
        .push(carve::api::DiagnosticCode::ImportElementDropped);
    options.max_losses = 0;
    options.max_nodes = Some(8);
    let imported = api::import_document(html, &options).expect("valid API result");
    assert_eq!(imported.source, "abc\n");
    assert!(imported.diagnostics.is_empty());
    assert_eq!(imported.suppressed_diagnostics, 0);
    options.max_nodes = Some(1);
    assert!(matches!(
        api::import_document(html, &options).unwrap_err(),
        api::Error::ImportLimit {
            option: ImportLimitOption::MaxNodes,
            ..
        }
    ));

    let reply: serde_json::Value = serde_json::from_str(&api::json::call(
        &json!({
            "call": "importDocument",
            "from": "html",
            "source": html,
            "options": {
                "allowLosses": ["import-element-dropped"],
                "maxLosses": 4,
                "maxNodes": 12,
                "maxDepth": 3
            }
        })
        .to_string(),
    ))
    .expect("valid API result");
    assert_eq!(reply["ok"]["source"], "abc\n", "{reply}");
    assert_eq!(reply["ok"]["diagnostics"], json!([]), "{reply}");
}

#[test]
fn explicit_html_import_uses_the_same_node_budget() {
    let mut options = ImportOptions::default();
    options.max_nodes = Some(1);
    let result = Carve::default().import_document("<p>x</p>", &options);
    assert!(matches!(
        result.unwrap_err(),
        api::Error::ImportLimit {
            option: ImportLimitOption::MaxNodes,
            ..
        }
    ));
}

#[test]
fn explicit_non_html_import_refuses_html_only_budgets() {
    let host = Carve::default();
    for (field, set_budget) in [("maxNodes", true), ("maxDepth", false)] {
        let mut options = ImportOptions::new(ImportFormat::Markdown);
        if set_budget {
            options.max_nodes = Some(0);
        } else {
            options.max_depth = Some(0);
        }
        let error = host
            .import_document("x", &options)
            .expect_err("HTML-only option must be refused");
        assert_eq!(error, api::Error::option(field, "HTML only"));
    }
}

#[test]
fn internal_formatting_keeps_positions_when_parse_returns_omit_them() {
    let mut options = carve::api::FormatOptions::default();
    options.includes = Some(Includes::new(Arc::new(|_| {
        Ok(carve::api::IncludeAnswer::new(
            b"included\n".to_vec(),
            "x".to_string(),
        ))
    })));
    let input = "# Header\n\n{{include x}}\n\n1. item\n";
    let expected = Carve::default()
        .format(input, &options)
        .expect("valid format");
    let mut parse_options = ParseOptions::default();
    parse_options.positions = false;
    let parsed = Carve::default()
        .parse(input, &parse_options)
        .expect("valid parse");
    assert!(!api::encode_tree(&parsed).contains("\"pos\""));
    let got = Carve::default()
        .format(input, &options)
        .expect("valid format");
    assert_eq!(got, expected);
    assert!(got.contains("1. item"));
}

#[test]
fn render_view_keeps_source_origins_when_parse_positions_are_off() {
    let view = Carve::default()
        .render_view("{$v}: X\n\n{{ $v }}\n", &RenderOptions::default())
        .expect("valid render view");
    let view = serde_json::to_value(view).expect("serializable render view");
    assert_eq!(view["children"][1]["origin"]["use"]["startLine"], 3);
}

#[test]
fn streaming_snapshots_omit_positions_on_both_parse_paths() {
    let mut options = api::StreamingOptions::default();
    options.positions = false;
    let mut session = api::StreamingSession::new(options.clone()).expect("valid session");
    let retained = session.append("abc\n\n").expect("valid append");
    assert!(!api::encode_tree(&retained.tree).contains("\"pos\""));
    let full = session
        .append("{$v}: X\n\n{{ $v }}\n")
        .expect("valid append");
    assert!(!api::encode_tree(&full.tree).contains("\"pos\""));
    let mut parse = ParseOptions::default();
    parse.positions = false;
    let fresh = api::parse("abc\n\n{$v}: X\n\n{{ $v }}\n", &parse).expect("valid parse");
    assert_eq!(api::encode_tree(&full.tree), api::encode_tree(&fresh));
}
