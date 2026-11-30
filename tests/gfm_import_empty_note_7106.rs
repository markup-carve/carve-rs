//! GFM import of bare list markers in repeated notes (carve#7106, ruled
//! 2026-11-30: follow cmark-gfm and carve-js main byte for byte).

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn gfm(source: &str) -> String {
    Carve::new()
        .import_from(
            source,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap_or_else(|e| panic!("{source:?}: {e}"))
        .source
}

/// A bare `+` is an empty list item, a two-space paragraph after a blank line
/// leaves the note, and the losing duplicate `[^n]` writes nothing.
#[test]
fn bare_markers_in_repeated_notes_follow_cmark_gfm() {
    let source = "[^m]: +\n[^n]: +\n[^n]: +\n\n  para\n\nsee[^m][^n]\n";
    assert_eq!(
        gfm(source),
        "para\n\nsee[^m][^n]\n\n[^m]: - %%\n\n[^n]: - %%\n",
    );
}

/// Four columns keep the paragraph in its note; on the losing duplicate it
/// goes with that definition.
#[test]
fn a_four_column_paragraph_stays_with_its_definition() {
    for (source, expected) in [
        (
            "[^n]: +\n\n    para\n\nsee[^n]\n",
            "see[^n]\n\n[^n]: - %%\n\n  para\n",
        ),
        (
            "[^n]: +\n[^n]: +\n\n    para\n\nsee[^n]\n",
            "see[^n]\n\n[^n]: - %%\n",
        ),
    ] {
        assert_eq!(gfm(source), expected, "{source:?}");
    }
}
