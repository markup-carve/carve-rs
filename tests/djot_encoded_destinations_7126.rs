//! carve#7126: the Djot HTML bridge encodes destinations that Carve cannot spell.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options};

fn imported(input: &str) -> (String, String) {
    let host = Carve::new();
    let result = host
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let html = host.render_tree(&result.tree, &Options::default()).unwrap();
    (result.source, html)
}

#[test]
fn inline_destinations_keep_whitespace_and_backticks_as_percent_bytes() {
    for label in ["[x]", "![x]"] {
        let (source, html) = imported(&format!("{label}(a` b `c)\n"));
        assert_eq!(source, format!("{label}(a%60%20b%20%60c)\n"));
        assert!(html.contains("a%60%20b%20%60c"), "{html}");
    }
    assert_eq!(imported("[x](a b)\n").0, "[x](a%20b)\n");
}

#[test]
fn references_notes_and_tables_use_the_same_destination_rule() {
    for (input, expected) in [
        ("[x][r]\n\n[r]: /a`b\n", "[x](/a%60b)\n"),
        ("y[^1]\n\n[^1]: [x](a b)\n", "y[^1]\n\n[^1]: [x](a%20b)\n"),
        ("| [x](a b) |\n", "| [x](a%20b) |\n"),
    ] {
        assert_eq!(imported(input).0, expected, "{input:?}");
    }
}

#[test]
fn quote_angle_and_unicode_whitespace_are_encoded() {
    for (input, expected) in [
        ("[x](a\"b)\n", "[x](a%22b)\n"),
        ("[x](a<b)\n", "[x](a%3Cb)\n"),
        ("[x](a\u{a0}b)\n", "[x](a%C2%A0b)\n"),
    ] {
        assert_eq!(imported(input).0, expected, "{input:?}");
    }
}

#[test]
fn escaped_spaces_in_destinations_are_decoded_before_encoding() {
    for label in ["[x]", "![x]"] {
        for destination in ["/a\\ b", "/a\\ b\\ c"] {
            let input = format!("{label}({destination})\n");
            let expected = format!("{label}({})\n", destination.replace("\\ ", "%20"));
            assert_eq!(imported(&input).0, expected, "{input:?}");
        }
    }
}
