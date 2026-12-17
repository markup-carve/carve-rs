use carve::lint::{LintOptions, lint};

const RAW_MESSAGE: &str = "These further words are not read as a title, label or attributes. The block opens without them. Use \"``` =html\" for the same block with only valid opener parts; put attributes on their own line above it.";

#[test]
fn raw_formats_use_the_further_words_catalog_message() {
    for opener in [
        "```=html x",
        "```=html\tfoo bar",
        "```=html~",
        "```=html \"t",
        "```=html \"t\" x",
    ] {
        let source = format!("{opener}\nx\n```\n");
        let findings: Vec<_> = lint(&source, &LintOptions::default())
            .into_iter()
            .filter(|d| d.code == "fence-title-syntax")
            .collect();
        assert_eq!(findings.len(), 1, "{opener:?}: {findings:?}");
        assert_eq!(findings[0].message, RAW_MESSAGE, "{opener:?}");
    }
}

#[test]
fn a_bare_fence_attribute_uses_the_further_words_message() {
    for (opener, end) in [("```{.a} extra", 13), ("```{.a} \"title\"", 15)] {
        let source = format!("{opener}\nx\n```\n");
        let findings: Vec<_> = lint(&source, &LintOptions::default())
            .into_iter()
            .filter(|d| d.code == "fence-title-syntax")
            .collect();
        assert_eq!(findings.len(), 1, "{opener:?}: {findings:?}");
        assert_eq!(findings[0].pos.as_ref().map(|p| p.start_column), Some(4));
        assert_eq!(findings[0].pos.as_ref().map(|p| p.end_offset), Some(end));
        assert_eq!(
            findings[0].message,
            "These further words are not read as a title, label or attributes. The block opens without them. Use \"```\" for the same block with only valid opener parts; put attributes on their own line above it."
        );
    }
}

#[test]
fn only_raw_formats_report_glued_attributes() {
    for opener in ["```js{.a}", "::: note{.a}", "```{.a}"] {
        let source = format!("{opener}\nx\n{}\n", &opener[..3]);
        assert!(
            lint(&source, &LintOptions::default()).is_empty(),
            "{opener}"
        );
    }
    for tail in ["", " y"] {
        let source = format!("```=html{{.a}}{tail}\nx\n```\n");
        let findings = lint(&source, &LintOptions::default());
        let parse: Vec<_> = findings
            .iter()
            .filter(|d| d.code.starts_with("fence-"))
            .collect();
        assert_eq!(parse.len(), 1);
        assert_eq!(parse[0].code, "fence-opener-fallback");
        assert_eq!(
            parse[0].message,
            r#"A raw fence opener takes no attributes, so "{.a}" after its format is not attached. The block opens without them. Put "{.a}" on its own line directly above "```=html"."#
        );
    }
}
