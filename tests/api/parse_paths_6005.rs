use carve::api::{self, Carve, FormatOptions, ParseOptions, RenderOptions};

#[test]
fn source_consumers_keep_the_fence_path_and_range() {
    let input = "```\nx\n";
    let rendered = api::render_with_diagnostics(input, &RenderOptions::default()).expect("render");
    assert_eq!(rendered.html.trim_end(), "<pre><code>x\n</code></pre>");
    for entries in [
        api::parse_with_diagnostics(input, &ParseOptions::default())
            .expect("parse")
            .diagnostics,
        rendered.diagnostics,
        api::lint(input, &api::LintOptions::default())
            .expect("lint")
            .diagnostics,
        Carve::new()
            .format_with_diagnostics(input, &FormatOptions::default())
            .expect("format")
            .diagnostics,
    ] {
        let d = entries
            .iter()
            .find(|d| d.code == "unclosed-code-fence")
            .expect("unclosed fence");
        assert_eq!(d.path.as_deref(), Some("/children/0"));
        let range = d.range.expect("range");
        assert_eq!((range.start_offset, range.end_offset), (0, 5));
    }
}

#[test]
fn parse_findings_locate_nested_blocks_and_later_definitions() {
    for (input, path) in [
        ("::: note\nx\n", "/children/0"),
        ("- ```\n  a\n", "/children/0/children/0/children/0"),
        ("[l]: /one\n[l]: /two\n", "/children/1"),
        ("{#x}\na\n\n{#x}\nb\n", "/children/1"),
        ("intro\n\n``` js foo bar\na\n", "/children/1"),
    ] {
        let parsed = api::parse_with_diagnostics(input, &ParseOptions::default()).expect("parse");
        assert!(!parsed.diagnostics.is_empty(), "{input}");
        for entry in parsed.diagnostics {
            assert_eq!(entry.path.as_deref(), Some(path), "{input} {entry:?}");
        }
    }
}

#[test]
fn nested_files_use_the_expanded_document_path() {
    use carve::include::{Cause, Includes, Request};
    use std::sync::Arc;
    let mut opts = RenderOptions::default();
    opts.includes = Some(Includes::new(Arc::new(|request: &Request<'_>| {
        let text = match request.path {
            "a.crv" => "inner\n\n{{ b.crv }}\n",
            "b.crv" => "```\nx\n",
            _ => return Err(Cause::NotFound),
        };
        Ok(api::IncludeAnswer::new(
            text.as_bytes().to_vec(),
            request.path.to_string(),
        ))
    })));
    let parsed = api::parse_with_diagnostics("intro\n\n{{ a.crv }}\n", &opts.parse_options())
        .expect("parse");
    let fence = parsed
        .diagnostics
        .iter()
        .find(|d| d.code == "unclosed-code-fence")
        .expect("included finding");
    assert_eq!(
        fence.path.as_deref(),
        Some("/children/1/children/1/children/0")
    );
}

#[test]
fn a_duplicate_id_after_a_snippet_keeps_its_authored_index() {
    let source = "{$s}: a *b* c\n\n{#x}\nfoo\n\n{{ $s }} [z]{#x}\n";
    let rendered = api::render_with_diagnostics(source, &RenderOptions::default()).expect("render");
    let duplicate = rendered
        .diagnostics
        .iter()
        .find(|d| d.code == "duplicate-id")
        .expect("duplicate");
    assert_eq!(duplicate.path.as_deref(), Some("/children/2/children/2"));
}
