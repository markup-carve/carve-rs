use carve::api::{Carve, ImportFormat, ImportOptions};

fn imported(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds")
        .source
}

#[test]
fn unclosed_fence_prevents_lazy_quote_continuation() {
    assert_eq!(
        imported("> - ```\n > j\nend\n"),
        "> - ```\n>   j\n>   ```\n\nend\n"
    );
    for (marker, list) in [("```", "-"), ("~~~", "-"), ("```", "1.")] {
        let input = format!("> {list} {marker}\n > j\nend\n");
        let output = imported(&input);
        assert!(output.ends_with("\n\nend\n"), "{input:?}: {output:?}");
    }
}

#[test]
fn a_quote_at_its_original_column_still_allows_lazy_paragraph_text() {
    assert_eq!(
        imported("> - ```\n> j\nend\n"),
        "> - ```\n>   ```\n>\n> j\n> end\n"
    );
}

#[test]
fn leaving_a_nested_quote_keeps_the_outer_paragraph_lazy() {
    assert_eq!(
        imported("> > - ```\n > j\nend\n"),
        "> > - ```\n> >   ```\n>\n> j\n> end\n"
    );
}
