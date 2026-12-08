use super::PROBE_SORTED;

/// The escape offsets a probe sorts for nested links (carve-js#5262).
fn sorted(n: usize) -> usize {
    let src = format!("{}^*[*x](u){}\n", "^*[*[[*".repeat(n), "^]]](u)".repeat(n));
    let before = PROBE_SORTED.with(std::cell::Cell::get);
    let written = crate::api::Carve::new()
        .format_with_diagnostics(src.as_str(), &crate::api::FormatOptions::default());
    assert!(written.is_ok_and(|w| w.diagnostics.is_empty()));
    PROBE_SORTED.with(std::cell::Cell::get) - before
}

#[test]
fn probe_escapes_sort_once_per_node_and_round() {
    let (small, large) = (sorted(300), sorted(1200));
    assert!(
        large <= small * 5,
        "n = 300 sorts {small} offsets, n = 1200 {large}"
    );
}
