use super::WRITTEN_BLOCKS;

/// The top-level blocks every write of a format with `carve.tabs` takes,
/// nested source-body writes included.
fn blocks_written(groups: usize) -> usize {
    let unit = |k: usize| {
        format!(
            ":::: tabs\n::: tab \"T0\"\nsee [x{k}][r{k}]\n:::\n\n::: tab \"T1\"\nb\n:::\n::::\n\n[r{k}]: http://x/{k}\n"
        )
    };
    let src: String = (0..groups).map(unit).collect::<Vec<_>>().join("\n");
    let opts = crate::api::FormatOptions {
        extensions: vec![crate::api::WriterExtension::Standard(
            crate::api::StandardExtension::Tabs,
        )],
        ..crate::api::FormatOptions::default()
    };
    let before = WRITTEN_BLOCKS.with(std::cell::Cell::get);
    let output = crate::api::Carve::new()
        .format_with_diagnostics(src.as_str(), &opts)
        .map_or_else(|e| e.to_string(), |w| w.source);
    assert_eq!(output, src);
    WRITTEN_BLOCKS.with(std::cell::Cell::get) - before
}

#[test]
fn source_bodies_do_not_copy_every_definition() {
    let (small, large) = (blocks_written(8), blocks_written(32));
    assert!(
        large <= small * 5,
        "8 groups write {small} blocks, 32 groups {large}"
    );
}
