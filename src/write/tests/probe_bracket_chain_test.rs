#[test]
fn preserves_long_escaped_bracket_content() -> Result<(), Box<dyn std::error::Error>> {
    let line = "\\[^[\\`[`[[^]\\[]][]\\[\n";
    for count in [390, 1560] {
        let source = line.repeat(count);
        let result = crate::api::Carve::new()
            .format_with_diagnostics(&source, &crate::api::FormatOptions::default())?;
        assert_eq!(
            result.source,
            format!(
                "{}{}",
                line.repeat(count - 1),
                line.strip_suffix("\\[\n").unwrap_or(line)
            ) + "[\n"
        );
        assert!(
            result.diagnostics.is_empty(),
            "{count} lines: {:?}",
            result.diagnostics
        );
    }
    Ok(())
}
