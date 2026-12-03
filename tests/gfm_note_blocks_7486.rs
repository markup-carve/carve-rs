//! carve#7486, carve-js#6151: GFM import of the blocks around a footnote definition.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

#[test]
fn blocks_around_a_note_stay_apart() {
    let cases = [
        (
            "- a\n  [^x]: # H\n  b\n- c\n",
            "- a\n\n  b\n- c\n\n[^x]: = H\n",
        ),
        (
            "- a\n  [^x]: # H\n  b\n  d\n- c\n",
            "- a\n\n  b\n  d\n- c\n\n[^x]: = H\n",
        ),
        (
            "- a\n  [^x]: # H\n  [^y]: # I\n  b\n  [^z]: # J\n  d\n",
            "- a\n\n  b\n\n  d\n\n[^x]: = H\n\n[^y]: = I\n\n[^z]: = J\n",
        ),
        (
            "> 1. a\n>    [^x]: # H\n>    b\n> 2. c\n",
            "> . a\n>\n>   b\n> . c\n\n[^x]: = H\n",
        ),
        (
            "- a\n  [^x]: # H\n\n  b\n- c\n",
            "- a\n\n  b\n\n- c\n\n[^x]: = H\n",
        ),
        ("- a\n  [^x]: # H\n- c\n", "- a\n- c\n\n[^x]: = H\n"),
        (
            "[^o]: Outer[^x]\n\n    [^x]: > q\n    > r\n\nT[^o]\n",
            "T[^o]\n\n[^o]: Outer[^x]\n\n  > r\n\n[^x]: > q\n",
        ),
        (
            "[^o]: Outer[^x]\n\n    [^x]: > q\n\n        > r\n\nT[^o]\n",
            "T[^o]\n\n[^o]: Outer[^x]\n\n[^x]: > q\n\n  > r\n",
        ),
        (
            "[^o]: Outer\n\n    [^x]: q\n    r\n",
            "[^o]: Outer\n\n[^x]: q\n  r\n",
        ),
        (
            "[^o]: Outer\n\n    [^x]: q\n    [^y]: r\n    s\n",
            "[^o]: Outer\n\n[^x]: q\n\n[^y]: r\n  s\n",
        ),
        (
            "> [^x]: q\n> [^y]: r\n> s\n",
            ">\n\n[^x]: q\n\n[^y]: r\n  s\n",
        ),
        ("> [^x]: q\n> - r\n>   s\n", "> - r\n>   s\n\n[^x]: q\n"),
    ];
    let failed: Vec<_> = cases
        .iter()
        .filter_map(|(source, expected)| {
            let written = Carve::new()
                .import_from(
                    source,
                    ImportFormat::Gfm,
                    &ImportOptions::default(),
                    &LossOptions::default(),
                )
                .unwrap()
                .source;
            (written != *expected).then_some((source, written))
        })
        .collect();
    assert!(failed.is_empty(), "{failed:#?}");
}
