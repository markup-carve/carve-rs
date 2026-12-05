//! A lone CR is a Djot line break on import, as LF and CRLF are (carve#7278).

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

/// The written source and each entry's code and byte range.
type Imported = (String, Vec<(String, Option<(usize, usize)>)>);

fn import(input: &str) -> Imported {
    let out = Carve::default()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    let codes = out
        .diagnostics
        .iter()
        .map(|d| {
            (
                d.code.to_string(),
                d.range.as_ref().map(|r| (r.start_offset, r.end_offset)),
            )
        })
        .collect();
    (out.source, codes)
}

#[test]
fn cr_only_input_imports_like_lf() {
    for lf in [
        "{.a}\n\n[^n]: note\n\nx[^n]\n",
        "- a\n- b\n\n> q\n> r\n",
        "{.c}\npara\n\n# H\n",
        "a\nb\n",
    ] {
        let cr = lf.replace('\n', "\r");
        let crlf = lf.replace('\n', "\r\n");
        let expected = import(lf);
        assert_eq!(import(&cr), expected, "{lf:?}");
        let (source, codes) = import(&crlf);
        assert_eq!(source, expected.0, "{lf:?}");
        assert_eq!(
            codes.iter().map(|c| &c.0).collect::<Vec<_>>(),
            expected.1.iter().map(|c| &c.0).collect::<Vec<_>>(),
            "{lf:?}"
        );
    }
}

/// carve-rs#5239: a backslash before CRLF is a hard break, as before LF.
#[test]
fn hard_break_before_crlf_imports_like_lf() {
    for (lf, expected) in [
        ("a\\\nb\n", "a\\\nb\n"),
        ("a \\\nb\n", "a\\\nb\n"),
        ("a\\ \nb\n", "a\\\nb\n"),
        ("> a\\\n> b\n", "> a\\\n> b\n"),
        ("a\\\n", "a\\\n"),
    ] {
        assert_eq!(import(lf).0, expected, "{lf:?}");
        assert_eq!(import(&lf.replace('\n', "\r\n")).0, expected, "{lf:?}");
    }
}
