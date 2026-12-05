use carve::api::{Carve, FormatOptions};

#[test]
fn terminal_hard_break_in_snippet_is_lost() {
    let source = "{$v}: a\\\n\n{{ $v }}\n";
    let written = Carve::new()
        .format_with_diagnostics(source, &FormatOptions::default())
        .unwrap();
    assert_eq!(written.output, "{$v}: a\n\n{{ $v }}\n");
    assert_eq!(written.diagnostics.len(), 1);
    assert_eq!(written.diagnostics[0].code, "structure-unspellable");
    assert_eq!(written.diagnostics[0].path.as_deref(), Some("/children/0"));
}
