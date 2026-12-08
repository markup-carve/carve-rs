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
        let direct = api::lint(source, &options)
            .expect("lint source")
            .diagnostics;
        let retained = api::lint(&prepared, &options)
            .expect("lint handle")
            .diagnostics;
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
    let direct = api::lint(source, &options)
        .expect("lint source")
        .diagnostics;
    assert!(!direct.is_empty());
    assert_eq!(
        api::lint(&prepared, &LintOptions::default())
            .expect("lint handle")
            .diagnostics,
        direct
    );
}

#[test]
fn generic_source_callers_keep_their_lint_contract() {
    fn generic<'a>(input: impl Into<api::Input<'a>>) -> Vec<api::Entry> {
        api::lint(input, &LintOptions::default())
            .expect("lint source")
            .diagnostics
    }
    assert_eq!(
        generic("Hello\n"),
        api::lint("Hello\n", &LintOptions::default())
            .expect("direct lint")
            .diagnostics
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
            .diagnostics
            .iter()
            .any(|entry| entry.code == "markdown-strong-double-star")
    );
}

fn parse_options(options: &LintOptions) -> api::Options {
    let mut parse = api::Options::default();
    parse.heading_ids = options.heading_ids;
    parse.raw_html = options.raw_html;
    parse.includes.clone_from(&options.includes);
    parse
}

/// The one parse a prepared lint keeps is the tree and record a separate parse
/// gives, for every pass the lint can take its parse findings from.
#[test]
fn prepared_lint_keeps_the_parse_of_every_lint_pass() {
    let resolver: api::Resolver = Arc::new(|request| match request.path {
        "a.crv" => Ok((b"# Inner\n\n**bold** [x](#nope)\n".to_vec(), "a.crv".into())),
        _ => Err(api::Cause::NotFound),
    });
    let sources = [
        "Hello\n",
        "```\nopen\n",
        "# Heading\n\n# Heading\n\n[broken][]\n",
        "{{ a.crv }}\n\n# Heading\n",
        "{{ missing.crv }}\n",
        "{{ a.crv }}\n\n{{ a.crv }}\n",
    ];
    for includes in [false, true] {
        for heading_ids in [api::HeadingIds::KeepCase, api::HeadingIds::Lower] {
            let mut options = LintOptions::default();
            options.heading_ids = heading_ids;
            if includes {
                options.includes = Some(api::Includes::new(Arc::clone(&resolver)));
            }
            for source in sources {
                let label = format!("{source:?} includes={includes} {heading_ids:?}");
                let prepared = api::prepare_lint(source, &options).expect("prepare lint");
                let parsed =
                    api::parse_with_diagnostics(source, &parse_options(&options)).expect("parse");
                assert_eq!(
                    api::encode_tree(prepared.document()),
                    api::encode_tree(&parsed.tree),
                    "{label}"
                );
                assert_eq!(prepared.parse_record(), parsed.diagnostics, "{label}");
                assert_eq!(
                    api::lint(&prepared, &options)
                        .expect("lint handle")
                        .diagnostics,
                    api::lint(source, &options)
                        .expect("lint source")
                        .diagnostics,
                    "{label}"
                );
            }
        }
    }
}

#[test]
fn prepared_lint_of_undecodable_bytes_matches_its_parse() {
    let options = LintOptions::default();
    let source: &[u8] = b"# Head\xff\n\n[broken][]\n";
    let prepared = api::prepare_lint(source, &options).expect("prepare lint");
    let parsed = api::parse_with_diagnostics(source, &parse_options(&options)).expect("parse");
    assert_eq!(
        api::encode_tree(prepared.document()),
        api::encode_tree(&parsed.tree)
    );
    assert_eq!(prepared.parse_record(), parsed.diagnostics);
    assert_eq!(
        api::lint(&prepared, &options)
            .expect("lint handle")
            .diagnostics,
        api::lint(source, &options)
            .expect("lint source")
            .diagnostics
    );
}
