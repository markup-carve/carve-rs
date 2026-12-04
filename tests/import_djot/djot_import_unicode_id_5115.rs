//! carve-rs#5115: Djot shorthand ids can contain Unicode letters.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options};

#[test]
fn unicode_word_id_survives_the_html_bridge() {
    let host = Carve::new();
    let result = host
        .import_from(
            "word{#über}\n",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    assert_eq!(result.source, "[word]{id=\"über\"}\n");
    assert_eq!(
        host.render_tree(&result.tree, &Options::default()).unwrap(),
        "<p><span id=\"über\">word</span></p>"
    );
}

#[test]
fn unicode_whitespace_is_not_a_shorthand_id_character() {
    for (input, expected) in [
        ("word{#a\u{a0}b}\n", "word{\\#a\u{a0}b}\n"),
        ("word{#\u{a0}b}\n", "word{#\u{a0}b}\n"),
        ("word{#a\u{a0}.class}\n", "[word]{#a .class}\n"),
        ("word{#a\u{feff}.class}\n", "[word]{#a .class}\n"),
        ("word{#a\u{85}b}\n", "[word]{id=\"a\u{85}b\"}\n"),
    ] {
        let result = Carve::new()
            .import_from(
                input,
                ImportFormat::Djot,
                &ImportOptions::default(),
                &LossOptions::default(),
            )
            .unwrap();
        assert_eq!(result.source, expected, "{input:?}");
    }
}
