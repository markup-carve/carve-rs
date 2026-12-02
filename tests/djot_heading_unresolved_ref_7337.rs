//! carve#7337: an unresolved empty-label Djot link in a heading keeps its literal text.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options};

fn imported(input: &str) -> (String, Vec<String>) {
    let result = Carve::new()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("Djot import succeeds");
    let losses = result
        .diagnostics
        .iter()
        .filter(|entry| entry.channel == "render-loss")
        .map(|entry| format!("{}: {}", entry.code, entry.message))
        .collect();
    (result.source, losses)
}

const LINK_LOSS: &str =
    "structure-unspellable: An unresolved Djot reference loses its link element.";

#[test]
fn heading_with_empty_text_unresolved_reference_keeps_its_text() {
    for (input, expected) in [
        ("# [][x]", "= [][x]\n"),
        ("## [][x]", "== [][x]\n"),
        ("> # [][x]", "> = [][x]\n"),
        ("# a [][x] b", "= a [][x] b\n"),
    ] {
        assert_eq!(
            imported(input),
            (expected.to_string(), vec![LINK_LOSS.to_string()]),
            "{input:?}"
        );
    }
}

#[test]
fn heading_text_renders_literally() {
    let (source, _) = imported("# [][x]");
    let html = Carve::new()
        .render(source.as_str(), &Options::default())
        .expect("renders");
    assert!(html.contains("<h1"), "{html}");
    assert!(html.contains(">[][x]</h1>"), "{html}");
}
