use carve::api::{self, LintOptions};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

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

#[test]
fn generic_source_callers_keep_their_lint_contract() {
    fn generic<'a>(input: impl Into<api::Input<'a>>) -> Vec<api::Entry> {
        api::lint(input, &LintOptions::default()).expect("lint source")
    }
    assert_eq!(
        generic("Hello\n"),
        api::lint("Hello\n", &LintOptions::default()).expect("direct lint")
    );
}

#[test]
fn prepared_lint_reuses_a_volatile_include_resolution() {
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&calls);
    let resolver: api::Resolver = Arc::new(move |_| {
        let content = if observed.fetch_add(1, Ordering::SeqCst) == 0 {
            "**bold**\n"
        } else {
            "plain\n"
        };
        Ok((content.as_bytes().to_vec(), "a.crv".into()))
    });
    let mut options = LintOptions::default();
    options.includes = Some(api::Includes::new(resolver));
    let prepared = api::prepare_lint("{{ a.crv }}\n", &options).expect("prepare lint");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(api::encode_tree(prepared.document()).contains("bold"));
    assert!(
        api::lint(&prepared, &options)
            .expect("lint handle")
            .iter()
            .any(|entry| entry.code == "markdown-strong-double-star")
    );
}
