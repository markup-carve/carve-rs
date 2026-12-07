use carve::lint::{LintOptions, lint};

#[test]
fn semantic_name_migration_reports_only_form_without_attributes() {
    let source = "Press :kbd[Tab] and :abbr[HTML]{title=\"x\"}; :cite[doe] :Kbd[x] [x]{kbd}.\n";
    let mut options = LintOptions::default();
    options.upgrade = true;
    let findings: Vec<_> = lint(source, &options)
        .into_iter()
        .filter(|finding| finding.code == "deprecated-semantic-name-form")
        .collect();
    assert_eq!(findings.len(), 2);
    assert_eq!(findings[0].pos.unwrap().start_offset, 6);
    assert_eq!(findings[0].pos.unwrap().end_offset, 15);
    assert_eq!(findings[1].pos.unwrap().start_offset, 20);
    assert_eq!(findings[1].pos.unwrap().end_offset, 31);
    assert!(
        lint(source, &LintOptions::default())
            .iter()
            .all(|finding| finding.code != "deprecated-semantic-name-form")
    );
}
