//! carve-rs#5116: a broken outer link tail keeps a valid inner link.
use carve::api::{Carve, ImportFormat, ImportOptions, RenderOptions};

#[test]
fn invalid_outer_tail_does_not_consume_inner_link() {
    let host = Carve::new();
    let result = host
        .import_document(
            "[a](b [c](d~x~) e)\n",
            &ImportOptions::new(ImportFormat::Djot),
        )
        .unwrap();
    assert_eq!(result.source, "[a](b [c](d~x~) e)\n");
    assert_eq!(
        host.render_tree(&result.tree, &RenderOptions::default())
            .unwrap(),
        "<p>[a](b <a href=\"d~x~\">c</a> e)</p>"
    );
}

#[test]
fn balanced_quotes_can_contain_destination_brackets() {
    let host = Carve::new();
    for (input, expected) in [
        ("[a](b \"[c]\" e)\n", "[a](b%20%22[c]%22%20e)\n"),
        ("[a](b '[c]' e)\n", "[a](b%20'[c]'%20e)\n"),
        ("[a](b `[c]` e)\n", "[a](b%20%60[c]%60%20e)\n"),
        ("[a](b \"[c](d)\" e)\n", "[a](b \u{201c}[c](d)\u{201d} e)\n"),
        ("[a](b '[c](d)' e)\n", "[a](b \u{2018}[c](d)\u{2019} e)\n"),
        ("[a](b `[c](d)` e)\n", "[a](b%20%60[c](d)%60%20e)\n"),
    ] {
        let result = host
            .import_document(input, &ImportOptions::new(ImportFormat::Djot))
            .unwrap();
        assert_eq!(result.source, expected, "{input:?}");
    }
}
