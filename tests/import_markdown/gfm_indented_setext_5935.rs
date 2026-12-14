use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn indented_hyphen_lines_do_not_make_setext_headings() {
    for (input, expected) in [
        (
            "1. [x]: /u\n    ---\n\t    ---\nfoo\n\t===\n",
            ". ***\n\n  ```\n   ---\n  ```\n\nfoo\n===\n\n[x]: /u\n",
        ),
        (
            "[x]: /u\n[y]: /v\n---\n    ---\nfoo\n===\n",
            "***\n\n```\n---\n```\n\n= foo\n\n[x]: /u\n\n[y]: /v\n",
        ),
        (
            "[x]: /u\n[y]: /v\n---\n\tx\n---\ny\n\t===\n",
            "***\n\n```\nx\n```\n\n***\n\ny\n===\n\n[x]: /u\n\n[y]: /v\n",
        ),
    ] {
        let result = Carve::new()
            .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
            .unwrap();
        assert_eq!(result.source, expected, "{input:?}");
        let headings: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|entry| entry.code == "markdown-setext-heading")
            .map(|entry| entry.assessment.as_ref().unwrap().source_line)
            .collect();
        assert_eq!(
            headings,
            if input.ends_with("foo\n===\n") {
                vec![5]
            } else {
                vec![]
            }
        );
    }
}

#[test]
fn quoted_indented_runs_keep_their_container_and_boundaries() {
    for (input, expected) in [
        (
            "> [x]: /u\n> ---\n>     ---\n> foo\n> ===\n",
            "> ***\n>\n> ```\n> ---\n> ```\n>\n> = foo\n\n[x]: /u\n",
        ),
        (
            "> > [x]: /u\n> > ---\n> >     x\n> > ---\n> > y\n> >     ===\n",
            "> > ***\n> >\n> > ```\n> > x\n> > ```\n> >\n> > ***\n> >\n> > y\n> > ===\n\n[x]: /u\n",
        ),
    ] {
        let result = Carve::new()
            .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
            .unwrap();
        assert_eq!(result.source, expected);
    }
}

#[test]
fn literal_fences_do_not_receive_parser_boundaries() {
    let input = "```\n[x]: /u\n---\n    ---\nfoo\n===\n```\n";
    let result = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
        .unwrap();
    assert_eq!(result.source, input);
}

#[test]
fn indented_code_with_quote_marker_is_not_a_quote() {
    let input = "[x]: /u\n---\n    >     ---\nfoo\n";
    let result = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
        .unwrap();
    assert!(result.source.contains("```\n>     ---\n```"));
}

#[test]
fn inserted_boundaries_preserve_diagnostic_positions() {
    let input = "---\nkey: value\n---\n[x]: /u\n---\n    code\n```rust extra\nx\n```\n";
    let result = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
        .unwrap();
    let yaml = result
        .diagnostics
        .iter()
        .find(|d| d.code == "markdown-yaml")
        .unwrap();
    assert_eq!(yaml.assessment.as_ref().unwrap().source_line, 1);
    let fence = result
        .diagnostics
        .iter()
        .find(|d| d.code == "import-attribute-dropped")
        .unwrap();
    let start = input.find("extra").unwrap();
    assert_eq!(fence.range.as_ref().unwrap().start_offset, start);
    assert_eq!(fence.range.as_ref().unwrap().end_offset, start + 5);
}
