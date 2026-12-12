//! carve#8090: preserve a first paragraph shadowed by frontmatter.
use carve::api::{Carve, FormatOptions};

#[test]
fn first_paragraph_before_frontmatter_opener_gets_blank_line() {
    let source = " ---\n---\n= ading that\n";
    let written = Carve::new()
        .format_with_diagnostics(source, &FormatOptions::default())
        .expect("format succeeds");
    assert_eq!(written.source, "\n---\n---\n= ading that\n");
    assert!(written.diagnostics.is_empty(), "{:?}", written.diagnostics);
}
