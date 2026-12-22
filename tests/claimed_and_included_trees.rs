use carve::api::{Carve, FormatOptions, ParseOptions, StandardExtension, Tree};
use carve::ast::owned::{BlockExtension, Node};

fn claimed(name: StandardExtension, source: &str) -> Tree {
    let mut host = Carve::new();
    host.enable_standard(name, false).expect("enable matcher");
    host.parse(source, &ParseOptions::default()).expect("parse")
}

fn block(tree: &Tree) -> &BlockExtension {
    let Some(Node::BlockExtension(ext)) = tree.document().children.first() else {
        panic!("missing claimed block")
    };
    ext
}

fn files(text: &'static str) -> carve::include::Includes {
    use carve::include::{Cause, Includes, Request};
    let resolver = std::sync::Arc::new(move |request: &Request<'_>| {
        if request.path == "a" {
            Ok(carve::api::IncludeAnswer::new(
                text.as_bytes().to_vec(),
                "a".to_string(),
            ))
        } else {
            Err(Cause::NotFound)
        }
    });
    Includes::new(resolver)
}

fn with_file(request: &str, text: &'static str) -> String {
    carve::api::json::call_with_includes(request, files(text))
}

#[test]
fn clear_inactive_reference_copies() {
    fn href(node: &Node) -> Option<&str> {
        let Node::Paragraph(p) = node else {
            panic!("expected a paragraph")
        };
        let Some(Node::Link(link)) = p.children.first() else {
            panic!("expected a reference")
        };
        link.href.as_deref()
    }
    let tree = claimed(StandardExtension::Details, ":::details\n[k]\n:::\n[k]: u");
    let ext = block(&tree);
    assert_eq!(href(ext.fallback.first().expect("fallback")), Some("u"));
    assert_eq!(
        href(ext.slot("body").expect("body").first().expect("paragraph")),
        None
    );
}

#[test]
fn generate_a_heading_id_only_in_the_selected_view() {
    let tree = claimed(StandardExtension::Details, ":::details\n= a\n:::");
    let ext = block(&tree);
    let Some(Node::Heading(active)) = ext.fallback.first() else {
        panic!("missing heading")
    };
    let Some(Node::Heading(inactive)) = ext.slot("body").expect("body").first() else {
        panic!("missing heading")
    };
    assert_eq!(active.generated_id.as_deref(), Some("a"));
    assert_eq!(inactive.generated_id, None);
}

#[test]
fn preserve_the_language_field_of_a_code_include() {
    let mut opts = ParseOptions::default();
    opts.includes = Some(files(""));
    let tree = Carve::new()
        .parse("{:a}\n{{ a @code }}", &opts)
        .expect("parse");
    let Some(Node::Include(inc)) = tree.document().children.first() else {
        panic!("missing include")
    };
    assert_eq!(inc.lang.as_deref(), Some("a"));
    let Some(Node::CodeBlock(code)) = inc.children.as_ref().and_then(|nodes| nodes.first()) else {
        panic!("missing code")
    };
    assert_eq!(code.lang.as_deref(), Some("a"));
    assert!(code.attrs.is_none());
}

#[test]
fn locate_a_failed_include_in_its_parent_tree() {
    let report = carve::api::json::call(r#"{"call":"parseWithDiagnostics","source":"{{ a }}"}"#);
    assert!(report.contains("include-no-resolver"), "{report}");
    assert!(report.contains(r#""path":"/children/0""#), "{report}");
}
#[test]
fn discard_diagnostics_from_a_failed_section_lookup() {
    let report = with_file(
        r#"{"call":"parseWithDiagnostics","source":"{{ a#i }}"}"#,
        "```",
    );
    assert!(report.contains("include-section"), "{report}");
    assert!(!report.contains("unclosed-code-fence"), "{report}");
}

#[test]
fn nested_failure_has_its_complete_path() {
    let report = with_file(
        r#"{"call":"parseWithDiagnostics","source":"{{ a }}"}"#,
        "{{ b }}",
    );
    assert!(report.contains("include-not-found"), "{report}");
    assert!(
        report.contains(r#""path":"/children/0/children/0""#),
        "{report}"
    );
}

#[test]
fn language_moves_to_the_claimed_node() {
    let tree = claimed(StandardExtension::MathBlock, "{:}\n```math\n```\n^ x");
    let math = block(&tree);
    assert_eq!(math.lang.as_deref(), Some(""));
    let Some(Node::CodeBlock(code)) = math.fallback.first() else {
        panic!("missing code")
    };
    assert_eq!(code.lang, None);
    let tree = claimed(StandardExtension::Details, "{:}\n:::details\n:::");
    assert_eq!(block(&tree).lang.as_deref(), Some(""));
    let tree = claimed(StandardExtension::Wiki, ":wiki[x]{:}");
    let Some(Node::Paragraph(p)) = tree.document().children.first() else {
        panic!("missing paragraph")
    };
    let Some(Node::InlineExtension(wiki)) = p.children.first() else {
        panic!("missing wiki")
    };
    assert_eq!(wiki.name.as_str(), "carve.wiki");
    assert_eq!(wiki.lang.as_deref(), Some(""));
}

#[test]
fn language_survives_both_levels_of_tab_readback() {
    let mut host = Carve::new();
    host.enable_standard(StandardExtension::Tabs, false)
        .expect("enable tabs");
    for src in [
        "{:en}\n:::: tabs\n::: tab \"One\"\nBody\n:::\n::::\n",
        ":::: tabs\n{:en}\n::: tab \"One\"\nBody\n:::\n::::\n",
    ] {
        let report = host
            .format_with_diagnostics(src, &FormatOptions::default())
            .expect("format");
        assert_eq!(report.source, src);
        assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);
    }
}

#[test]
fn included_sources_use_the_registered_matchers() {
    let report = with_file(
        r#"{"call":"lint","source":"{{ a }}","options":{"extensions":["carve.wiki"]}}"#,
        ":wiki[{a}|x]",
    );
    assert!(!report.contains("unattached-inline-attribute"), "{report}");
    assert!(report.contains("\"ok\""), "{report}");
}

#[test]
fn claimed_include_failures_follow_the_body_slot() {
    let mut host = Carve::new();
    host.enable_standard(StandardExtension::Details, false)
        .expect("details");
    for (includes, expected) in [
        (None, "/children/0/slots/body/0"),
        (
            Some(files("{{ b }}")),
            "/children/0/slots/body/0/children/0",
        ),
    ] {
        let mut opts = ParseOptions::default();
        opts.includes = includes;
        let parsed = host
            .parse_with_diagnostics(":::details\n{{ a }}\n:::", &opts)
            .expect("parse");
        assert_eq!(
            parsed.diagnostics.first().and_then(|d| d.path.as_deref()),
            Some(expected),
            "{:?}",
            parsed.diagnostics
        );
    }
}

#[test]
fn claimed_spoiler_preserves_nested_extension_language() {
    let report = carve::api::json::call(
        r#"{"call":"render","source":":::spoiler\n:custom[x]{#i :fr}\n:::","options":{"extensions":["carve.spoiler"]}}"#,
    );
    assert!(report.contains(r#"lang=\"fr\""#), "{report}");
}

#[test]
fn failure_paths_agree_after_claims_on_every_surface() {
    for call in ["parseWithDiagnostics", "renderWithDiagnostics", "lint"] {
        let request = r#"{"call":"CALL","source":":::details\n{{ a }}\n:::","options":{"extensions":["carve.details"]}}"#.replace("CALL",call);
        let report = carve::api::json::call(&request);
        assert!(report.contains("include-no-resolver"), "{report}");
        assert!(
            report.contains(r#""path":"/children/0/slots/body/0""#),
            "{report}"
        );
    }
}

#[test]
fn prepared_lint_keeps_claims_for_alternate_and_expanded_passes() {
    use carve::api::{HeadingIds, LintExtension, LintOptions, prepare_lint};
    for policy in [HeadingIds::KeepCase, HeadingIds::Lower] {
        for expanded in [false, true] {
            let mut opts = LintOptions::default();
            opts.heading_ids = policy;
            opts.extensions = vec![LintExtension::Standard(StandardExtension::Details)];
            opts.includes = expanded.then(|| files("{{ b }}"));
            let report = prepare_lint(":::details\n{{ a }}\n:::", &opts).expect("prepared lint");
            assert!(block(report.document()).slot("body").is_some());
            let expected = if expanded {
                "/children/0/slots/body/0/children/0"
            } else {
                "/children/0/slots/body/0"
            };
            assert_eq!(
                report.diagnostics().first().and_then(|d| d.path.as_deref()),
                Some(expected)
            );
        }
    }
}

#[test]
fn keep_language_on_callout_fallbacks() {
    let report = carve::api::json::call(
        r#"{"call":"render","source":"{:fr}\n```\na <1>\n```\n\n{:es}\n<1> One","options":{"extensions":["carve.codeCallouts"]}}"#,
    );
    for lang in ["fr", "es"] {
        assert!(report.contains(&format!("lang=\\\"{lang}\\\"")), "{report}");
    }
}

#[test]
fn expanded_lint_respects_claims_in_both_files() {
    let nested = with_file(
        r#"{"call":"lint","source":"{{ a }}","options":{"extensions":["carve.details"]}}"#,
        ":::details\n{{ b }}\n:::",
    );
    assert!(
        nested.contains("/children/0/children/0/slots/body/0"),
        "{nested}"
    );
    let finding = with_file(
        r#"{"call":"lint","source":":::details\n{{ a }}\n:::","options":{"extensions":["carve.details"]}}"#,
        "a{x}",
    );
    assert!(
        finding.contains("/children/0/slots/body/0/children/0"),
        "{finding}"
    );
}

fn lint_claim(
    source: &str,
    ext: StandardExtension,
    included: Option<&'static str>,
) -> carve::api::LintResult {
    use carve::api::{LintExtension, LintOptions, lint};
    let mut opts = LintOptions::default();
    opts.extensions = vec![LintExtension::Standard(ext)];
    opts.includes = included.map(files);
    lint(source, &opts).expect("lint")
}

#[test]
fn claimed_fence_warning_uses_the_body_slot() {
    for (ext, source, path) in [
        (
            StandardExtension::Details,
            ":::details\n```",
            "/children/0/slots/body/0",
        ),
        (
            StandardExtension::CodeGroup,
            "::: code-group\n%% hi\n```rust\nx",
            "/children/0/slots/panels/0",
        ),
    ] {
        let report = lint_claim(source, ext, None);
        let fence = report
            .diagnostics
            .iter()
            .find(|d| d.code.as_str() == "unclosed-code-fence")
            .expect("fence");
        assert_eq!(fence.path.as_deref(), Some(path));
    }
}

#[test]
fn lint_expanded_files_in_the_authored_slot_and_resolve_once() {
    for (ext, source, file, path) in [
        (
            StandardExtension::Details,
            "{{ a #K }}",
            "= K\n\n::: details\na{x}\n:::",
            "/children/0/children/1/slots/body/0",
        ),
        (
            StandardExtension::ListTable,
            "::: list-table\n- - {{ a }}\n:::",
            "a{x}",
            "/children/0/slots/rows/0",
        ),
    ] {
        let report = lint_claim(source, ext, Some(file));
        let warning = report
            .diagnostics
            .iter()
            .find(|d| d.code.as_str() == "unattached-inline-attribute")
            .expect("attribute");
        assert!(
            warning.path.as_deref().is_some_and(|p| p.starts_with(path)),
            "{warning:?}"
        );
    }
    let report = lint_claim(
        "[x]: u\n\n{{ a }}",
        StandardExtension::Details,
        Some(":::details\n[k][x]\n:::"),
    );
    assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);
}

#[test]
fn different_columns_keep_their_own_overlap_warnings() {
    let report = lint_claim(
        "{aligns=right,left}\n|={<} a |={>} b |\n",
        StandardExtension::Details,
        None,
    );
    assert_eq!(
        report
            .diagnostics
            .iter()
            .filter(|d| d.code.as_str() == "table-column-overlap")
            .count(),
        2
    );
}

#[test]
fn keep_claimed_owners_on_titles_and_selected_fences() {
    for (ext, source, included, code, path) in [
        (
            StandardExtension::Spoiler,
            "{#x}\nhi\n\n::: spoiler \"[y]{#x}\"\nz\n:::",
            None,
            "duplicate-id",
            "/children/1/slots/title/0",
        ),
        (
            StandardExtension::MathBlock,
            "{{ a #K }}",
            Some("= K\n\n```math\na\n```\n^ a{x}"),
            "unattached-inline-attribute",
            "/children/0/children/1/fallback/0/caption/children/0",
        ),
    ] {
        let report = lint_claim(source, ext, included);
        let entry = report
            .diagnostics
            .iter()
            .find(|d| d.code.as_str() == code)
            .expect("finding");
        assert_eq!(entry.path.as_deref(), Some(path));
    }
}

#[test]
fn prepared_byte_input_retains_the_claimed_tree() {
    use carve::api::{LintExtension, LintOptions, prepare_lint};
    let mut opts = LintOptions::default();
    opts.extensions = vec![LintExtension::Standard(StandardExtension::Details)];
    let bytes = b":::details\na{x}\n:::\n\n\xff";
    let report = prepare_lint(bytes.as_slice(), &opts).expect("prepared lint");
    assert!(block(report.document()).slot("body").is_some());
}

#[test]
fn distinguish_claimed_captions_and_filtered_comments() {
    for (ext, source, code, path) in [
        (
            StandardExtension::ListTable,
            "{#i}\nx\n\n:::list-table \"[a]{#i}\"\n- - cell\n:::",
            "duplicate-id",
            "/children/1/slots/caption/0",
        ),
        (
            StandardExtension::CodeGroup,
            "::: code-group\n```js\n```\n%%%\nhey",
            "unclosed-comment-fence",
            "/children/0/fallback/1",
        ),
    ] {
        let report = lint_claim(source, ext, None);
        let entry = report
            .diagnostics
            .iter()
            .find(|d| d.code.as_str() == code)
            .expect("finding");
        assert_eq!(entry.path.as_deref(), Some(path));
    }
}

#[test]
fn a_resolved_cross_reference_is_not_broken_in_its_inactive_copy() {
    let report = lint_claim(
        "# a\n\n:::details\n</#a>\n:::",
        StandardExtension::Details,
        None,
    );
    assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);
}

#[test]
fn fallback_title_does_not_supply_a_physical_paragraph_line() {
    for name in ["details", "spoiler"] {
        let ext = if name == "details" {
            StandardExtension::Details
        } else {
            StandardExtension::Spoiler
        };
        for (title, body, expected) in [
            ("Heading", "---", None),
            (" *a", "---", Some("unclosed-inline-emphasis")),
            ("Heading", "text\n---", Some("setext-heading-underline")),
        ] {
            let input = format!(":::{name} \"{title}\"\n{body}\n:::");
            let result = lint_claim(&input, ext, None);
            let codes: Vec<_> = result.diagnostics.iter().map(|d| d.code.as_str()).collect();
            assert_eq!(codes, expected.into_iter().collect::<Vec<_>>(), "{input}");
        }
    }
}

#[test]
fn parse_and_lint_agree_on_the_surviving_duplicate_id_owner() {
    use carve::api::{LintExtension, LintOptions, prepare_lint};
    for (ext, body, expected) in [
        (
            StandardExtension::CodeGroup,
            ":::code-group \"[x]{#i}\"\n```js \"Unrelated\"\ny\n```\n:::",
            "/children/1",
        ),
        (
            StandardExtension::CodeGroup,
            ":::code-group \"[x]{#i}\"\n```js\ny\n```\n:::",
            "/children/1",
        ),
        (
            StandardExtension::ColorSwatch,
            ":color[[red]{#i}]",
            "/children/1/children/0/slots/value/0",
        ),
        (
            StandardExtension::Term,
            ":term[[red]{#i}]",
            "/children/1/children/0/slots/text/0",
        ),
        (
            StandardExtension::Wiki,
            ":wiki[label|[red]{#i}]",
            "/children/1/children/0",
        ),
        (
            StandardExtension::Spoiler,
            ":spoiler[[red]{#i}]",
            "/children/1/children/0/children/0",
        ),
    ] {
        let source = format!("{{#i}}\na\n\n{body}");
        let mut host = Carve::new();
        host.enable_standard(ext, false).expect("enable");
        let parsed = host
            .parse_with_diagnostics(source.as_str(), &ParseOptions::default())
            .expect("parse");
        let mut opts = LintOptions::default();
        opts.extensions = vec![LintExtension::Standard(ext)];
        let prepared = prepare_lint(source.as_str(), &opts).expect("lint");
        for entries in [parsed.diagnostics.as_slice(), prepared.diagnostics()] {
            let entry = entries
                .iter()
                .find(|d| d.code.as_str() == "duplicate-id")
                .expect("duplicate");
            assert_eq!(entry.path.as_deref(), Some(expected), "{body}");
        }
    }
}

#[test]
fn unrelated_div_does_not_change_heading_resolution() {
    use carve::api::{HeadingIds, LintExtension, LintOptions, lint};
    let mut opts = LintOptions::default();
    opts.extensions = vec![LintExtension::Standard(StandardExtension::Details)];
    for suffix in ["", "\n\n:::other\nx\n:::", "\n\n:::details\nx\n:::"] {
        let source = format!("# A\n\n</#a>{suffix}");
        for (policy, broken) in [(HeadingIds::Lower, false), (HeadingIds::KeepCase, true)] {
            opts.heading_ids = policy;
            let report = lint(source.as_str(), &opts).expect("lint");
            let count = report
                .diagnostics
                .iter()
                .filter(|d| d.code.as_str() == "broken-crossref")
                .count();
            assert_eq!(count, usize::from(broken), "{source}");
        }
    }
}

#[test]
fn code_payload_is_literal_even_when_the_file_is_also_claimed() {
    for (source, index) in [
        ("{{ a @code }}", 0),
        ("{{ a }}\n\n{{ a @code }}", 1),
        ("{{ a @code }}\n\n{{ a }}", 0),
    ] {
        let report = lint_claim(source, StandardExtension::Wiki, Some(":wiki[a\u{202e}b|x]"));
        let findings: Vec<_> = report
            .diagnostics
            .iter()
            .filter(|d| d.code.as_str() == "bidi-control-in-source")
            .collect();
        assert_eq!(findings.len(), 1, "{source}");
        let expected = format!("/children/{index}/children/0");
        assert_eq!(findings[0].path.as_deref(), Some(expected.as_str()));
        assert_eq!(findings[0].range.expect("control").start_offset, 7);
    }
}

#[test]
fn expanded_include_renders_inside_a_claimed_fallback() {
    for name in ["spoiler", "spoilerBlock", "details"] {
        let mark = if name == "details" {
            "details"
        } else {
            "spoiler"
        };
        let request = format!(
            r#"{{"call":"renderWithDiagnostics","source":":::{mark}\n{{{{ a }}}}\n:::","options":{{"extensions":["carve.{name}"]}}}}"#
        );
        let result = with_file(&request, "Hello");
        assert!(result.contains("<p>Hello</p>"), "{result}");
        assert!(!result.contains("include-unresolved"), "{result}");
    }
}

#[test]
fn inline_claims_in_titles_and_captions_keep_their_own_slots() {
    use carve::api::{LintExtension, LintOptions, lint};
    let mut opts = LintOptions::default();
    let mut host = Carve::new();
    for ext in [StandardExtension::ColorSwatch, StandardExtension::Details] {
        host.enable_standard(ext, false).expect("register");
        opts.extensions.push(LintExtension::Standard(ext));
    }
    for (body, expected) in [
        (
            ":::details \":color[[red]{#i}]\"\ny\n:::",
            "/children/1/slots/title/0/slots/value/0",
        ),
        (
            ":::box \":color[[red]{#i}]\"\ny\n:::",
            "/children/1/title/0/slots/value/0",
        ),
        (
            "| cell |\n^ :color[[red]{#i}]",
            "/children/1/caption/children/0/children/0/slots/value/0",
        ),
    ] {
        let source = format!("{{#i}}\na\n\n{body}");
        let parsed = host
            .parse_with_diagnostics(source.as_str(), &ParseOptions::default())
            .expect("parse");
        let linted = lint(source.as_str(), &opts).expect("lint");
        for entries in [parsed.diagnostics, linted.diagnostics] {
            let entry = entries
                .iter()
                .find(|e| e.code.as_str() == "duplicate-id")
                .expect("duplicate");
            assert_eq!(entry.path.as_deref(), Some(expected), "{body}");
        }
    }
}

#[test]
fn claimed_fence_caption_keeps_its_nested_inline_owner() {
    use carve::api::{LintExtension, LintOptions, lint};
    let mut opts = LintOptions::default();
    let mut host = Carve::new();
    for ext in [
        StandardExtension::ImgFenceImg,
        StandardExtension::ColorSwatch,
    ] {
        host.enable_standard(ext, false).expect("register");
        opts.extensions.push(LintExtension::Standard(ext));
    }
    let source = "{#i}\na\n\n```img\nx\n```\n^ :color[[z]{#i}]";
    let parsed = host
        .parse_with_diagnostics(source, &ParseOptions::default())
        .expect("parse");
    let linted = lint(source, &opts).expect("lint");
    for entries in [parsed.diagnostics, linted.diagnostics] {
        let duplicate = entries
            .iter()
            .find(|e| e.code.as_str() == "duplicate-id")
            .expect("duplicate");
        assert_eq!(
            duplicate.path.as_deref(),
            Some("/children/1/fallback/0/caption/children/0/children/0/slots/value/0")
        );
    }
}

#[test]
fn lint_only_selected_table_fields_at_their_file_offsets() {
    let source = "{table}\n{{ a @code:csv @rows:2-2 }}";
    let discarded = "name,age\ny,2\n%% b\u{202e}a,3";
    let kept = "{table}\n{{ a @code:csv @cols:\"name\" @rows:3-3 }}";
    let dropped = "{table}\n{{ a @code:csv @cols:\"age\" @rows:3-3 }}";
    for (input, owner) in [
        (source.to_owned(), None),
        (dropped.to_owned(), None),
        (kept.to_owned(), Some(0)),
        (format!("{source}\n\n{dropped}\n\n{kept}"), Some(2)),
    ] {
        let report = lint_claim(&input, StandardExtension::Wiki, Some(discarded));
        let controls: Vec<_> = report
            .diagnostics
            .iter()
            .filter(|d| d.code.as_str() == "bidi-control-in-source")
            .collect();
        assert_eq!(controls.len(), usize::from(owner.is_some()), "{input}");
        if let Some(index) = owner {
            let path = format!("/children/{index}/children/0");
            assert_eq!(controls[0].path.as_deref(), Some(path.as_str()));
            assert_eq!(controls[0].range.expect("control").start_offset, 17);
        }
    }
}

#[test]
fn section_inside_a_claim_keeps_the_selected_paragraph_path() {
    let report = lint_claim(
        "{{ a #K }}",
        StandardExtension::Details,
        Some("::: details\n= K\n\na{x}\n:::"),
    );
    let entry = report
        .diagnostics
        .iter()
        .find(|e| e.code.as_str() == "unattached-inline-attribute")
        .expect("hint");
    assert_eq!(entry.path.as_deref(), Some("/children/0/children/1"));
}

#[test]
fn keep_table_controls_in_footer_and_projected_quoted_header_column() {
    for (source, text) in [
        (
            "{table footer-rows=1}\n{{ a @code:csv @rows:2-2 }}",
            "head\na\nz\u{202e}x\n\n",
        ),
        (
            "{table}\n{{ a @code:csv @cols:\"name \" }}",
            "\"name\" ,age\nz\u{202e}x,2",
        ),
    ] {
        let report = lint_claim(source, StandardExtension::Wiki, Some(text));
        let diagnostic = report
            .diagnostics
            .iter()
            .find(|e| e.code.as_str() == "bidi-control-in-source")
            .expect("selected control");
        assert_eq!(
            diagnostic.range.expect("control").start_offset,
            text.find('\u{202e}').expect("control offset")
        );
    }
}

#[test]
fn preserve_local_notes_in_included_extension_views() {
    for (name, renderer) in [
        ("spoiler", "{}"),
        ("spoilerBlock", r#"{"carve.spoilerBlock":"standard"}"#),
    ] {
        let request = format!(
            r#"{{"call":"renderWithDiagnostics","source":"::: spoiler\n{{{{ a }}}}\n:::","options":{{"extensions":["carve.{name}"],"renderers":{renderer}}}}}"#
        );
        let report = with_file(&request, "x[^k]\n\n[^k]: inner");
        assert!(report.contains("doc-noteref"), "{report}");
        assert_eq!(report.matches("doc-endnotes").count(), 1, "{report}");
        assert!(report.contains("inner<a"), "{report}");
    }
}

#[test]
fn a_claimed_code_include_is_still_literal() {
    let report = lint_claim(
        "{{ a @code:math }}",
        StandardExtension::MathBlock,
        Some("a{x}"),
    );
    assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);
}

#[test]
fn follow_selected_blocks_after_leaving_their_group() {
    for (ext, file, code, path) in [
        (
            StandardExtension::Tabs,
            ":::: tabs\n{#K}\n::: tab \"One\"\na{x}\n:::\n::::",
            "unattached-inline-attribute",
            "/children/0/children/0/children/0",
        ),
        (
            StandardExtension::CodeGroup,
            "::: code-group\n{#K}\n```js\nz\u{202e}x\n```\n:::",
            "bidi-control-in-source",
            "/children/0/children/0",
        ),
    ] {
        let report = lint_claim("{{ a #K }}", ext, Some(file));
        let diagnostic = report
            .diagnostics
            .iter()
            .find(|e| e.code.as_str() == code)
            .expect("finding");
        assert_eq!(diagnostic.path.as_deref(), Some(path));
    }
}

#[test]
fn keep_the_document_note_number_in_a_rendered_slot() {
    let report = with_file(
        r#"{"call":"renderWithDiagnostics","source":"top[^t]\n\n::: details\n{{ a }}\n:::\n\n[^t]: top note","options":{"extensions":["carve.details"],"renderers":{"carve.details":"standard"}}}"#,
        "x[^k]\n\n[^k]: inner",
    );
    assert!(
        report.contains(r##"id=\"fnref2\" href=\"#fn2\""##),
        "{report}"
    );
    assert!(report.contains("<sup>2</sup>"), "{report}");
    assert_eq!(report.matches("doc-endnotes").count(), 1, "{report}");
}

#[test]
fn keep_included_definitions_local_to_their_file_in_a_rendered_slot() {
    let report = with_file(
        r#"{"call":"renderWithDiagnostics","source":"::: details\noutside[k][k]\n\n{{ a }}\n:::\n\n[k]: /outside","options":{"extensions":["carve.details"],"renderers":{"carve.details":"standard"}}}"#,
        "inside[k][k]\n\n[k]: /inside",
    );
    assert!(
        report.contains(r#"outside<a href=\"/outside\""#),
        "{report}"
    );
    assert!(report.contains(r#"inside<a href=\"/inside\""#), "{report}");
}

#[test]
fn synthetic_fallback_title_diagnostics_name_the_surviving_div() {
    let report = lint_claim(
        "{{ a #K }}",
        StandardExtension::Tabs,
        Some(":::: tabs\n{#K}\n::: tab \"*bad\"\nx\n:::\n::::"),
    );
    let entry = report
        .diagnostics
        .iter()
        .find(|e| e.code.as_str() == "unclosed-inline-emphasis")
        .expect("emphasis");
    assert_eq!(entry.path.as_deref(), Some("/children/0/children/0"));
}

#[test]
fn retained_references_look_outward_from_the_included_file() {
    for (definition, text) in [
        ("[k]: /url", ":index[[x][k]]"),
        ("[^k]: foot", ":index[[^k]]"),
    ] {
        let request = r#"{"call":"lint","source":"DEF\n\n{{ a }}","options":{"extensions":["carve.indexTerm"]}}"#;
        let report = with_file(&request.replace("DEF", definition), text);
        assert!(report.contains(r#""diagnostics":[]"#), "{report}");
    }
}
