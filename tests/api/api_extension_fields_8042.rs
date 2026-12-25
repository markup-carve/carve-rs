use carve::api::{
    self, Carve, FormatOptions, LintExtension, StandardExtension, StandardOptions, WriterExtension,
};

#[test]
fn lint_extensions_preserve_registered_names() {
    let standard: LintExtension = "carve.tabs".parse().expect("catalog name");
    let registered: LintExtension = "example.generatedIds".parse().expect("registered name");
    assert_eq!(standard, LintExtension::Standard(StandardExtension::Tabs));
    assert_eq!(
        registered,
        LintExtension::Registered("example.generatedIds".to_owned())
    );
    let mut options = api::LintOptions::default();
    options.extensions = vec![standard, registered];
    assert_eq!(options.extensions[1].as_str(), "example.generatedIds");
    assert!(api::lint("= Title\n", &options).is_ok());
}

#[test]
fn typed_tabs_selection_matches_enabled_host_across_source_shapes() {
    let mut host = Carve::new();
    host.enable_standard(StandardExtension::Tabs, StandardOptions::new())
        .expect("standard extension");
    let mut options = FormatOptions::default();
    options.extensions = vec![WriterExtension::Standard(StandardExtension::Tabs)];
    let plain = Carve::new();
    let mut checked = 0;
    for depth in 1..=10 {
        for siblings in 0..10 {
            for trailing in 0..10 {
                let mut source = "= Heading\n\n".repeat(depth);
                source.push_str(":::: tabs\n::: tab \"A\"\nBody\n:::\n::::\n");
                source.push_str(&"\n- sibling\n".repeat(siblings));
                source.push_str(&"\nEnd\n".repeat(trailing));
                let selected = plain.format(&source, &options).expect("typed selection");
                let enabled = host
                    .format(&source, &FormatOptions::default())
                    .expect("enabled host");
                assert_eq!(
                    selected, enabled,
                    "depth={depth} siblings={siblings} trailing={trailing}"
                );
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 1_000);
}
