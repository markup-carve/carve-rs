use carve::api::{self, LintOptions};

#[test]
fn prepared_lint_retains_document_parse_record_and_findings() {
    let options = LintOptions::default();
    for source in ["Hello\n", "```\nopen\n", "# Heading\n\n[broken][]\n"] {
        let prepared = api::prepare_lint(source, &options).expect("prepare lint");
        let direct = api::lint(source, &options).expect("lint source");
        let retained = api::lint(&prepared, &options).expect("lint handle");
        assert_eq!(retained, direct, "{source:?}");
        assert_eq!(
            api::encode_tree(prepared.document()),
            api::encode_tree(&api::parse(source, &api::Options::default()).expect("parse"))
        );
        if source.starts_with("```") {
            assert!(
                prepared
                    .parse_record()
                    .iter()
                    .any(|entry| entry.code == "unclosed-code-fence")
            );
        }
    }
}

#[test]
fn prepared_lint_uses_captured_options() {
    let mut options = LintOptions::default();
    options.upgrade = true;
    let source = "ü#1a\n";
    let prepared = api::prepare_lint(source, &options).expect("prepare lint");
    assert!(prepared.options().upgrade);
    let direct = api::lint(source, &options).expect("lint source");
    assert!(!direct.is_empty());
    assert_eq!(
        api::lint(&prepared, &LintOptions::default()).expect("lint handle"),
        direct
    );
}
