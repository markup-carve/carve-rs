#[test]
fn lint_the_claimed_tree_without_wiki_target_metadata() {
    let report = carve::api::json::call(
        r#"{"call":"lint","source":":wiki[{a}|x]","options":{"extensions":["carve.wiki"]}}"#,
    );
    assert!(report.contains(r#""diagnostics":[]"#), "{report}");
}
#[test]
fn omit_references_consumed_by_a_citation_key() {
    let report = carve::api::json::call(
        r#"{"call":"lint","source":":cite[[^x]a]","options":{"extensions":["carve.cite"]}}"#,
    );
    assert!(report.contains(r#""diagnostics":[]"#), "{report}");
}
#[test]
fn check_the_fallback_title_for_open_emphasis() {
    let report = carve::api::json::call(
        r#"{"call":"lint","source":":::details \" *a\"","options":{"extensions":["carve.details"]}}"#,
    );
    assert!(report.contains(r"unclosed-inline-emphasis"), "{report}");
    assert!(
        report.contains(r"/children/0/fallback/0/children/0"),
        "{report}"
    );
}
#[test]
fn locate_body_findings_in_the_claimed_slot() {
    let report = carve::api::json::call(
        r#"{"call":"lint","source":":::details\na{x}\n:::","options":{"extensions":["carve.details"]}}"#,
    );
    assert!(report.contains(r"/children/0/slots/body/0"), "{report}");
}

#[test]
fn reference_resolution_comes_from_the_active_copy() {
    let report = carve::api::json::call(
        r#"{"call":"lint","source":":::details\n[x][]\n:::\n[x]: u","options":{"extensions":["carve.details"]}}"#,
    );
    assert!(report.contains(r#""diagnostics":[]"#), "{report}");
}

#[test]
fn one_finding_per_source_construct_in_claimed_bodies() {
    use carve::api::{LintExtension, LintOptions, StandardExtension};
    for (name, src, path) in [
        (
            StandardExtension::Spoiler,
            ":spoiler[[^x]]",
            "/children/0/children/0/children/0",
        ),
        (
            StandardExtension::Details,
            "::::details\n:::details \" *a\"\n:::\n::::",
            "/children/0/slots/body/0/fallback/0/children/0",
        ),
        (
            StandardExtension::Details,
            ":::details\n||\n+|x|\n:::",
            "/children/0/slots/body/0/children/0/children/0",
        ),
    ] {
        let mut opts = LintOptions::default();
        opts.extensions = vec![LintExtension::Standard(name)];
        let entries = carve::api::lint(src, &opts).expect("lint").diagnostics;
        assert_eq!(entries.len(), 1, "{entries:?}");
        assert_eq!(entries.first().and_then(|d| d.path.as_deref()), Some(path));
    }
}

#[test]
fn claimed_blocks_keep_their_source_layout() {
    use carve::api::{LintExtension, LintOptions, StandardExtension};
    for (name, src, code) in [
        (
            StandardExtension::Details,
            "::::details\n:::",
            "colon-fence-length-mismatch",
        ),
        (
            StandardExtension::Tabs,
            ":::tabs\n::::tab \"a\"\n:::",
            "colon-fence-length-mismatch",
        ),
        (
            StandardExtension::Details,
            ":::details\n[k]: u\n:::",
            "definition-in-container",
        ),
        (
            StandardExtension::MathBlock,
            ":::figure\n```math\n```\n^ #\n:::",
            "figure-group-panel-number",
        ),
    ] {
        let mut opts = LintOptions::default();
        opts.extensions = vec![LintExtension::Standard(name)];
        let entries = carve::api::lint(src, &opts).expect("lint").diagnostics;
        let lint: Vec<_> = entries
            .iter()
            .filter(|d| d.channel == carve::api::DiagnosticChannel::Lint)
            .map(|d| d.code.as_str())
            .collect();
        assert_eq!(lint, [code], "{src:?} {entries:?}");
    }
}

#[test]
fn alternate_heading_policy_keeps_wiki_claims() {
    let report = carve::api::json::call(
        r#"{"call":"lint","source":":wiki[[here](u)|x]","options":{"extensions":["carve.wiki"],"headingIds":"lower","rules":{"non-descriptive-link-text":"on"}}}"#,
    );
    assert!(report.contains(r#""diagnostics":[]"#), "{report}");
}

#[test]
fn a_control_in_a_claimed_body_belongs_to_the_slot() {
    let report = carve::api::json::call(
        r#"{"call":"lint","source":":::details\na\u202eb\n:::","options":{"extensions":["carve.details"]}}"#,
    );
    assert!(
        report.contains("/children/0/slots/body/0/children/0"),
        "{report}"
    );
}

#[test]
fn a_copied_admonition_generates_only_one_id() {
    let report = carve::api::json::call(
        r#"{"call":"lint","source":":::: details\n::: warning \"Notice\"\nbody\n:::\n::::\n\n[link](#adm-2)","options":{"extensions":["carve.details"]}}"#,
    );
    assert!(report.contains("broken-fragment-link"), "{report}");
}

#[test]
fn template_evidence_counts_authored_runs() {
    for (body, expected) in [("a{x}", 1), ("a{x} b{y}", 0)] {
        let request = r#"{"call":"lint","source":":spoiler[BODY]","options":{"extensions":["carve.spoiler"]}}"#.replace("BODY", body);
        let report = carve::api::json::call(&request);
        assert_eq!(
            report.matches("unattached-inline-attribute").count(),
            expected,
            "{report}"
        );
        if expected == 1 {
            assert!(report.contains("/children/0/children/0"), "{report}");
        }
    }
}

#[test]
fn resolved_reference_evidence_uses_the_authored_slot() {
    let report = carve::api::json::call(
        r#"{"call":"lint","source":":::details\n[here][x]\n:::\n[x]: #no","options":{"extensions":["carve.details"],"rules":{"non-descriptive-link-text":"on"}}}"#,
    );
    assert!(report.contains("broken-fragment-link"), "{report}");
    assert!(report.contains("non-descriptive-link-text"), "{report}");
    assert_eq!(
        report
            .matches("/children/0/slots/body/0/children/0")
            .count(),
        2,
        "{report}"
    );
}

#[test]
fn template_runs_share_their_authored_paragraph_across_copies() {
    let paragraphs = r"a{x} *z* b{y}\n\n".repeat(6);
    let request = r#"{"call":"lint","source":":::details\nBODY:::","options":{"extensions":["carve.details"]}}"#.replace("BODY", &paragraphs);
    let report = carve::api::json::call(&request);
    assert!(report.contains(r#""diagnostics":[]"#), "{report}");
}

#[test]
fn slot_only_references_use_the_core_targets() {
    use carve::api::json::call;
    for request in [
        r#"{"call":"lint","source":":index[[x][k]]\n\n[k]: /url","options":{"extensions":["carve.indexTerm"]}}"#,
        r#"{"call":"lint","source":"= A\n\n:index[</#A>]","options":{"extensions":["carve.indexTerm"]}}"#,
    ] {
        let report = call(request);
        assert!(report.contains(r#""diagnostics":[]"#), "{report}");
    }
    let missing = call(
        r#"{"call":"lint","source":":index[[x][k]]","options":{"extensions":["carve.indexTerm"]}}"#,
    );
    assert!(missing.contains("unresolved-reference-link"), "{missing}");
    assert!(
        missing.contains("/children/0/children/0/slots/term/0"),
        "{missing}"
    );
}

#[test]
fn a_duplicate_id_keeps_its_owner_in_the_index_term() {
    let report = carve::api::json::call(
        r#"{"call":"renderWithDiagnostics","source":"{#i}\nx\n\n:index[[red]{#i}]","options":{"extensions":["carve.index"],"renderers":{"carve.index":"standard"}}}"#,
    );
    assert!(report.contains("duplicate-id"), "{report}");
    assert!(
        report.contains("/children/1/children/0/slots/term/0"),
        "{report}"
    );
}

#[test]
fn lint_the_inline_caption_of_a_list_table() {
    let report = carve::api::json::call(
        r#"{"call":"lint","source":"::: list-table \"[x][missing]\"\n- - hi\n:::","options":{"extensions":["carve.listTable"]}}"#,
    );
    assert!(report.contains("unresolved-reference-link"), "{report}");
    assert!(report.contains("/children/0/slots/caption/0"), "{report}");
}

#[test]
fn inspect_resolved_and_nested_link_labels() {
    for request in [
        r#"{"call":"lint","source":":index[[here][k]]\n\n[k]: /ok","options":{"extensions":["carve.indexTerm"],"rules":{"non-descriptive-link-text":"on"}}}"#,
        r#"{"call":"lint","source":"[[click]{.x} here](x)","options":{"headingIds":"lower","rules":{"non-descriptive-link-text":"on"}}}"#,
    ] {
        let report = carve::api::json::call(request);
        assert!(report.contains("non-descriptive-link-text"), "{report}");
        assert!(!report.contains("unresolved-reference-link"), "{report}");
    }
}

#[test]
fn closing_brackets_in_comments_do_not_end_a_link_label() {
    let report = carve::api::json::call(
        r#"{"call":"lint","source":"[{%]%}here](x)","options":{"headingIds":"lower","rules":{"non-descriptive-link-text":"on"}}}"#,
    );
    assert!(report.contains("non-descriptive-link-text"), "{report}");
}

#[test]
fn retained_include_references_can_fall_back_to_document_headings() {
    use carve::include::{Includes, Request};
    for (text, missing) in [
        ("[x][k]", false),
        (":index[[x][k]]", false),
        ("![x][k]", true),
        ("[x][missing]", true),
    ] {
        let resolver = std::sync::Arc::new(move |_: &Request<'_>| {
            Ok(carve::api::IncludeAnswer::new(
                text.as_bytes().to_vec(),
                "a".to_string(),
            ))
        });
        let report = carve::api::json::call_with_includes(
            r#"{"call":"lint","source":"= k\n\n:::details\n{{ a }}\n:::","options":{"extensions":["carve.details","carve.indexTerm"]}}"#,
            Includes::new(resolver),
        );
        assert_eq!(
            report.contains("unresolved-reference-link"),
            missing,
            "{report}"
        );
    }
}

#[test]
fn report_controls_in_the_display_without_counting_target_metadata() {
    let report = carve::api::json::call(
        r#"{"call":"lint","source":":wiki[Page|a\u202eb]","options":{"extensions":["carve.wiki"]}}"#,
    );
    assert!(report.contains("bidi-control-in-source"), "{report}");
    assert!(report.contains(r#""startOffset":12"#), "{report}");
    assert!(report.contains(r#""endOffset":15"#), "{report}");
    let hidden = carve::api::json::call(
        r#"{"call":"lint","source":":wiki[Pa\u202ege|ab]","options":{"extensions":["carve.wiki"]}}"#,
    );
    assert!(!hidden.contains("bidi-control-in-source"), "{hidden}");
}

#[test]
fn links_read_the_visible_term_label_and_its_images() {
    for (source, warn) in [
        ("[:term[here]](u)", true),
        ("[here :term[guide]](u)", false),
        ("[here :term[![alt](img)]](u)", false),
    ] {
        let request = r#"{"call":"lint","source":"SOURCE","options":{"extensions":["carve.term"],"rules":{"non-descriptive-link-text":"on"}}}"#;
        let report = carve::api::json::call(&request.replace("SOURCE", source));
        assert_eq!(
            report.contains("non-descriptive-link-text"),
            warn,
            "{report}"
        );
    }
}

#[test]
fn count_only_authored_marks_in_fragment_targets() {
    let report = carve::api::json::call(
        r#"{"call":"lint","source":":::details\nx[^n]\n:::\n\n[^n]: foot\n\n[link](#fnref1-2)","options":{"extensions":["carve.details"]}}"#,
    );
    assert!(report.contains("broken-fragment-link"), "{report}");
}

#[test]
fn a_title_keeps_its_paragraph_template_context() {
    let report = carve::api::json::call(
        r#"{"call":"lint","source":":::details \"a{x} b{y}\"\ny\n:::","options":{"extensions":["carve.details"]}}"#,
    );
    assert!(report.contains(r#""diagnostics":[]"#), "{report}");
}

#[test]
fn lint_the_wiki_display_at_its_contributing_source_runs() {
    for (source, offset) in [
        (r":wiki[Pa\u202ege]", 8),
        (r":wiki[Page|a\u202eb{% \u202e %}]", 12),
    ] {
        let request =
            r#"{"call":"lint","source":"SOURCE","options":{"extensions":["carve.wiki"]}}"#;
        let output = carve::api::json::call(&request.replace("SOURCE", source));
        assert_eq!(
            output.matches("bidi-control-in-source").count(),
            1,
            "{output}"
        );
        assert!(
            output.contains(&format!(r#""startOffset":{offset}"#)),
            "{output}"
        );
    }
    let tokens = carve::api::json::call(
        r#"{"call":"lint","source":":wiki[Page|see #123 and @alice]","options":{"extensions":["carve.wiki"],"platforms":["github"]}}"#,
    );
    assert!(tokens.contains("platform-issue-reference"), "{tokens}");
    assert!(tokens.contains("platform-mention-token"), "{tokens}");
}

#[test]
fn wiki_text_contributes_to_the_containing_paragraph() {
    for (source, count) in [(":wiki[Page|a{x}]", 1), ("a{x} :wiki[Page|b{y}]", 0)] {
        let request =
            r#"{"call":"lint","source":"SOURCE","options":{"extensions":["carve.wiki"]}}"#;
        let output = carve::api::json::call(&request.replace("SOURCE", source));
        assert_eq!(
            output.matches("unattached-inline-attribute").count(),
            count,
            "{output}"
        );
    }
}

#[test]
fn lint_flattened_runs_by_their_plain_text_and_physical_offsets() {
    for (source, code) in [
        (r":cite[a\u202eb]", "bidi-control-in-source"),
        (":cite[see #123]", "platform-issue-reference"),
        (":wiki[`Page|view` #123 | end]", "platform-issue-reference"),
        (":wiki[see #123 :index[x|y]]", "platform-issue-reference"),
        (r":wiki[Page|**bold\ntext**]", "markdown-strong-double-star"),
        (":spoiler[:wiki[Page|a{x}]]", "unattached-inline-attribute"),
    ] {
        let request = r#"{"call":"lint","source":"SOURCE","options":{"extensions":["carve.cite","carve.wiki","carve.spoiler"],"platforms":["github"]}}"#;
        let output = carve::api::json::call(&request.replace("SOURCE", source));
        assert_eq!(output.matches(code).count(), 1, "{source} {output}");
    }
}

#[test]
fn keep_escaped_offsets_and_omit_nontext_from_flattened_runs() {
    for (source, ext, expected) in [
        (
            r":wiki[P|a\\!b{x}]",
            "wiki",
            Some(("unattached-inline-attribute", 12)),
        ),
        (":cite[a{% **hi** %}z]", "cite", None),
        (":wiki[P|a{% **hi** %}z]", "wiki", None),
        (":wiki[`P|**strong**`]", "wiki", None),
        (
            r":wiki[`P|a\u202eb`]",
            "wiki",
            Some(("bidi-control-in-source", 10)),
        ),
        (
            ":wiki[P|:cite[see #123]]",
            "cite",
            Some(("platform-issue-reference", 18)),
        ),
    ] {
        let request = r#"{"call":"lint","source":"SOURCE","options":{"extensions":["carve.EXT"],"platforms":["github"]}}"#;
        let output = carve::api::json::call(&request.replace("SOURCE", source).replace("EXT", ext));
        if let Some((code, offset)) = expected {
            assert!(output.contains(code), "{source} {output}");
            assert!(
                output.contains(&format!(r#""startOffset":{offset}"#)),
                "{source} {output}"
            );
        } else {
            assert!(output.contains(r#""diagnostics":[]"#), "{source} {output}");
        }
    }
}

#[test]
fn specialized_scans_follow_the_visible_inline_owner() {
    for (source, ext, code, offset) in [
        (":term[*a {/b*/}]", "term", "braced-span-opener-as-text", 9),
        (
            ":color[*a {/b*/}]",
            "colorSwatch",
            "braced-span-opener-as-text",
            10,
        ),
        (
            r"{$v}: Beta\n\n:::details\n= A :term[{{ $v }}] {{ $v }}\n:::",
            "term",
            "snippet-in-heading-id",
            33,
        ),
        (
            r":wiki[``P|`ab`a\u202eb``]",
            "wiki",
            "bidi-control-in-source",
            15,
        ),
    ] {
        let request = r#"{"call":"lint","source":"SOURCE","options":{"extensions":["carve.EXT","carve.details"]}}"#;
        let output = carve::api::json::call(&request.replace("SOURCE", source).replace("EXT", ext));
        assert_eq!(output.matches(code).count(), 1, "{source} {output}");
        assert!(
            output.contains(&format!(r#""startOffset":{offset}"#)),
            "{source} {output}"
        );
    }
}

#[test]
fn index_delimiters_are_authored_but_not_part_of_the_heading_id() {
    let out = carve::api::json::call(
        r#"{"call":"lint","source":":index[*a {/b*/}]","options":{"extensions":["carve.indexTerm"]}}"#,
    );
    assert!(
        out.contains("braced-span-opener-as-text") && out.contains("/slots/term/0/children/0"),
        "{out}"
    );
    let out = carve::api::json::call(
        r#"{"call":"lint","source":"{$v}: Beta\n\n= A :term[:index[{{ $v }}]]","options":{"extensions":["carve.term"]}}"#,
    );
    assert!(!out.contains("snippet-in-heading-id"), "{out}");
}

#[test]
fn a_nested_claim_leaves_its_text_out_of_the_display() {
    for (nested, ext) in [
        ("term", "carve.term"),
        ("term", "carve.glossary"),
        ("color", "carve.colorSwatch"),
        ("cite", "carve.references"),
    ] {
        let request = r#"{"call":"lint","source":":wiki[a\u202eb :NESTED[x|y]]","options":{"extensions":["carve.wiki","EXT"]}}"#;
        let output = carve::api::json::call(&request.replace("NESTED", nested).replace("EXT", ext));
        assert_eq!(
            output.matches("bidi-control-in-source").count(),
            1,
            "{ext} {output}"
        );
        assert!(output.contains(r#""startOffset":7"#), "{ext} {output}");
    }
    // Without its matcher the nested pipe still ends the target.
    let output = carve::api::json::call(
        r#"{"call":"lint","source":":wiki[a\u202eb :term[x|y]]","options":{"extensions":["carve.wiki"]}}"#,
    );
    assert!(output.contains(r#""diagnostics":[]"#), "{output}");
}

#[test]
fn a_lowered_heading_reports_its_first_authored_snippet_once() {
    for (heading, offset) in [
        ("A :index[{{ $v }}] {{ $v }}", Some(44)),
        ("A {{ $v }} {{ $v }}", Some(27)),
        ("A :index[{{ $v }}]", None),
    ] {
        let request = r#"{"call":"lint","source":"{$v}: Beta\n\n:::details\n= HEADING\n:::","options":{"extensions":["carve.details"]}}"#;
        let output = carve::api::json::call(&request.replace("HEADING", heading));
        assert_eq!(
            output.matches("snippet-in-heading-id").count(),
            usize::from(offset.is_some()),
            "{heading} {output}"
        );
        if let Some(offset) = offset {
            assert!(
                output.contains(&format!(r#""startOffset":{offset}"#))
                    && output.contains(r#""path":"/children/1/slots/body/0""#),
                "{heading} {output}"
            );
        }
    }
}

#[test]
fn a_label_suggestion_reads_the_heading_lookup_text() {
    for (heading, ext, label, suggested) in [
        ("A :wiki[X|B]", "carve.wiki", "a b", false),
        ("A :wiki[X|B]", "carve.wiki", "a", true),
        ("A :term[B]", "carve.term", "a b", false),
        ("A :spoiler[B]", "carve.spoiler", "a b", true),
    ] {
        let request = r#"{"call":"lint","source":"= HEADING\n\n[x][LABEL]","options":{"extensions":["EXT"]}}"#;
        let output = carve::api::json::call(
            &request
                .replace("HEADING", heading)
                .replace("LABEL", label)
                .replace("EXT", ext),
        );
        assert_eq!(
            output.matches("unresolved-reference-link").count(),
            1,
            "{heading} {output}"
        );
        assert_eq!(
            output.contains("differs only in case"),
            suggested,
            "{heading} {output}"
        );
    }
}

#[test]
fn a_snippet_use_in_flattened_content_is_a_use() {
    for (use_, ext) in [
        (":wiki[{{ $v }}]", "carve.wiki"),
        (":wiki[P|{{ $v }}]", "carve.wiki"),
        (":cite[P|{{ $v }}]", "carve.cite"),
        (
            r#"::: code-group \"{{ $v }}\"\n```js\ny\n```\n:::"#,
            "carve.codeGroup",
        ),
    ] {
        let request =
            r#"{"call":"lint","source":"{$v}: Beta\n\nUSE","options":{"extensions":["EXT"]}}"#;
        let output = carve::api::json::call(&request.replace("USE", use_).replace("EXT", ext));
        assert!(output.contains(r#""diagnostics":[]"#), "{use_} {output}");
    }
    let output = carve::api::json::call(
        r#"{"call":"lint","source":"{$v}: Beta\n\n:wiki[P]","options":{"extensions":["carve.wiki"]}}"#,
    );
    assert_eq!(output.matches("unused-snippet").count(), 1, "{output}");
}

/// The code, path and start byte of each finding.
fn findings(source: &str, extensions: &[&str]) -> Vec<(String, String, u64)> {
    let request = serde_json::json!({"call": "lint", "source": source, "options": {
        "extensions": extensions, "rules": {"non-descriptive-link-text": "on"}}});
    let reply: serde_json::Value =
        serde_json::from_str(&carve::api::json::call(&request.to_string())).expect("JSON reply");
    let text = |value: &serde_json::Value| value.as_str().unwrap_or_default().to_string();
    reply["ok"]["diagnostics"]
        .as_array()
        .expect("a lint report")
        .iter()
        .map(|d| {
            let start = d["range"]["startOffset"].as_u64().unwrap_or(u64::MAX);
            (text(&d["code"]), text(&d["path"]), start)
        })
        .collect()
}

fn codes(source: &str, extensions: &[&str]) -> Vec<(String, u64)> {
    let found = findings(source, extensions);
    found.into_iter().map(|(code, _, at)| (code, at)).collect()
}

#[test]
fn a_reference_in_an_index_entry_reads_the_claimed_headings() {
    let extensions = ["carve.term", "carve.indexTerm"];
    for source in [
        "= A :term[B]\n\n</#A> :index[</#A>]",
        "= A :term[B]\n\n:index[*</#A>*] :term[:index[</#A>]]",
        "= A :term[B]\n\nx^[:index[</#A>]]\n\n| :index[</#A>] |",
        "= A :term[B]\n\n[A][] :index[[A][]]",
        "[x]: u\n\n:index[[text][x]] :index[![a][x]]",
    ] {
        assert_eq!(codes(source, &extensions), [], "{source}");
    }
    let crossref = |at| ("broken-crossref".to_string(), at);
    assert_eq!(
        codes("= A :term[B]\n\n</#A-B> :index[</#A-B>]", &extensions),
        [crossref(14), crossref(29)]
    );
    let link = |at| ("unresolved-reference-link".to_string(), at);
    assert_eq!(
        codes("= A :term[B]\n\n[A B][] :index[[A B][]]", &extensions),
        [link(14), link(29)]
    );
}

#[test]
fn a_link_in_an_index_entry_keeps_its_claimed_text() {
    for source in [
        ":index[[:wiki[X|here]](u)]",
        ":index[[:wiki[X|here]][k]]\n\n[k]: u",
    ] {
        assert_eq!(
            findings(source, &["carve.wiki", "carve.indexTerm"]),
            [(
                "non-descriptive-link-text".to_string(),
                "/children/0/children/0/slots/term/0".to_string(),
                7
            )],
            "{source}"
        );
    }
}
