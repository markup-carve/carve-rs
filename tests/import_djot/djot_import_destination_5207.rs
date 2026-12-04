//! carve-rs#5207: a `]` inside a link destination ends the link text again before `(`, `[` or `{`.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options};

fn source(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn canceled_destination_is_text() {
    let carve = Carve::new();
    let imported = source("[a](b]{not valid})\n");
    assert_eq!(imported, "[a](b]{not valid})\n");
    let tree = carve.parse(&imported, &Options::default()).unwrap();
    assert_eq!(
        carve.render_tree(&tree, &Options::default()).unwrap(),
        "<p>[a](b]{not valid})</p>"
    );
}

#[test]
fn reclosed_link_text_follows_djot() {
    let cases = [
        (
            "[t](u][r]z) after ~z~\n\n[r]: v\n",
            "[t\\](u](v)z) after {,z,}\n",
        ),
        ("[a](b](c)\n", "[a\\](b](c)\n"),
        ("[a](b][c]\n\n[c]: d\n", "[a\\](b](d)\n"),
        ("[x [a](b](c) y\n", "\\[x [a\\](b](c) y\n"),
        ("[a](b]c)\n", "[a](b]c)\n"),
        ("[a]([b](c))\n", "\\[a]([b](c))\n"),
    ];
    for (input, expected) in cases {
        assert_eq!(source(input), expected, "{input:?}");
    }
}
