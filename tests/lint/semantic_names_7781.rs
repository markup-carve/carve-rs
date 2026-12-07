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
    let first = findings[0].pos.expect("first form has a source range");
    let second = findings[1].pos.expect("second form has a source range");
    assert_eq!((first.start_offset, first.end_offset), (6, 15));
    assert_eq!((second.start_offset, second.end_offset), (20, 31));
    assert!(
        lint(source, &LintOptions::default())
            .iter()
            .all(|finding| finding.code != "deprecated-semantic-name-form")
    );

    let code_bracket = ":kbd[`]` x]\n";
    let finding = lint(code_bracket, &options)
        .into_iter()
        .find(|finding| finding.code == "deprecated-semantic-name-form")
        .expect("the enclosing extension is reported");
    assert_eq!(
        finding.pos.expect("the extension has a range").end_offset,
        11
    );
}
