use carve::api::{Carve, FormatOptions};

#[test]
fn terminal_hard_break_in_snippet_is_kept() {
    let source = "{$v}: a\\\n\n{{ $v }}\n";
    let written = Carve::new()
        .format_with_diagnostics(source, &FormatOptions::default())
        .unwrap();
    assert_eq!(written.source, source);
    assert!(written.diagnostics.is_empty());
}
