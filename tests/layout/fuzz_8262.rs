use carve::api::{Carve, FormatOptions};

#[test]
fn strong_near_misses_are_not_abbreviation_definitions() -> Result<(), Box<dyn std::error::Error>> {
    for source in ["*[]:*\n", "*[x]:y*\n", "*[a-b]: x*\n", "*[é]: x*\n"] {
        let result = Carve::new().format_with_diagnostics(source, &FormatOptions::default())?;
        assert_eq!(result.source, source);
        assert!(result.diagnostics.is_empty());
    }
    Ok(())
}
