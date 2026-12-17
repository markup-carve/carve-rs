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
