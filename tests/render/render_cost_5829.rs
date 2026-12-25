use carve::RenderOptions;

#[test]
fn long_source_render_matches_the_html_entry() {
    let sources = [
        format!("{}\n", "x ".repeat(1024)),
        format!("{}\n", "*".repeat(2048)),
        format!("{}\n", "{".repeat(2048)),
        format!("{}\n", ":".repeat(2048)),
        format!("{}x\n", "\t".repeat(2048)),
        "x $ y\n".to_string(),
        "{$v}: *word*\n\nx {{ $v }}\n".to_string(),
    ];
    let options = RenderOptions::default();
    for source in sources {
        let with_diagnostics = carve::render_with_diagnostics(&source, &options);
        assert_eq!(with_diagnostics.html, carve::render(&source, &options));
    }
}
