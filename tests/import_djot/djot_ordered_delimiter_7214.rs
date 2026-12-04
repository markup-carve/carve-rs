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
    let html = host.render_tree(&result.tree, &Options::default()).unwrap();
    (result.source, html)
}

#[test]
fn closing_parenthesis_survives_in_every_list_context() {
    for (input, marker) in [
        ("1) a\n2) b", "1)"),
        ("a) a\nb) b", "a)"),
        ("I) a\nII) b", "I)"),
        ("> 1) a\n> 2) b", "1)"),
        ("- parent\n\n  1) a\n  2) b", "1)"),
    ] {
        let (source, html) = imported(input);
        assert!(source.contains(&format!("{marker} a")), "{input}: {source}");
        assert!(html.contains("data-delim=\")\""), "{input}: {html}");
    }
}

#[test]
fn period_and_fully_parenthesized_lists_keep_their_mapping() {
    assert!(!imported("1. a\n2. b").0.contains("1) a"));
    assert!(!imported("(1) a\n(2) b").0.contains("1) a"));
}
