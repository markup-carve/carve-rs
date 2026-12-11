//! carve#8059, C2-W-003, C2-W-059: an authored fallback keeps the canonical space inside a multiline comment.
use carve::api::{Carve, FormatOptions};

#[test]
fn a_repaired_multiline_comment_formats_twice_to_the_same_bytes() {
    let carve = Carve::new();
    for source in [
        "> > {%\n%}`\n> >`=\\`\\`}\\`}`",
        "> > {%\n%}`\n> >`=\\`\\`}\\`}",
        "> {%\n%}`\n> `=\\`\\`}\\`}",
        "{%\n%}`\n`=\\`\\`}\\`}",
        ". \\`{%\n%}\\`\\`}`",
    ] {
        for normalize in [false, true] {
            let mut opts = FormatOptions::default();
            opts.normalize = normalize;
            let first = carve.format_with_diagnostics(source, &opts).unwrap();
            let second = carve
                .format_with_diagnostics(first.source.as_str(), &opts)
                .unwrap();
            assert!(
                first.diagnostics.is_empty(),
                "{source:?}: {:?}",
                first.diagnostics
            );
            assert!(
                second.diagnostics.is_empty(),
                "{source:?}: {:?}",
                second.diagnostics
            );
            assert_eq!(
                second.source, first.source,
                "{source:?} normalize={normalize}"
            );
        }
    }
}

#[test]
fn the_reproduction_writes_the_expected_bytes() {
    let out = Carve::new()
        .format("> > {%\n%}`\n> >`=\\`\\`}\\`}`", &FormatOptions::default())
        .unwrap();
    assert_eq!(out, "> > {%\n> >  %}`\n> > >`=\\`\\`}\\`}\\`\n");
}
