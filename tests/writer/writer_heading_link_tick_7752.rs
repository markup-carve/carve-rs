use carve::api::{Carve, FormatOptions, ParseOptions, WriteOptions};

// carve#7752 ruling: the bare heading reports a code span, so both backtick runs take the kind escape (C2-W-088)
// and the verified candidate keeps them (C2-W-091), as in a paragraph.
#[test]
fn heading_link_tick_keeps_both_kind_escapes() {
    let carve = Carve::new();
    for (source, expected) in [
        (
            "intro\n\n# [\\`a]()a` *b*\n",
            "intro\n\n= [\\`a]()a\\` *b*\n",
        ),
        ("# [\\`a]()a` *b*\n", "= [\\`a]()a\\` *b*\n"),
        ("== [\\`a]()a`\n", "== [\\`a]()a\\`\n"),
        ("= x [\\`a](x)a` b\n", "= x [\\`a](x)a\\` b\n"),
        ("[\\`a]()a` *b*\n", "[\\`a]()a\\` *b*\n"),
        ("> [\\`a]()a`\n", "> [\\`a]()a\\`\n"),
    ] {
        let formatted = carve.format(source, &FormatOptions::default()).unwrap();
        assert_eq!(formatted, expected, "fmt {source:?}");
        assert_eq!(
            carve.format(expected, &FormatOptions::default()).unwrap(),
            expected,
            "stable {expected:?}"
        );
        let tree = carve.parse(source, &ParseOptions::default()).unwrap();
        assert_eq!(
            carve.write(&tree, &WriteOptions::default()).unwrap(),
            expected,
            "write {source:?}"
        );
    }
}
