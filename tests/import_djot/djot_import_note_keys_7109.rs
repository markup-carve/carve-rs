//! Port of Rust 0.1.14
//! `a_djot_table_caption_and_an_empty_note_body_survive_import.rs::a_non_empty_footnote_body_is_untouched`
//! for markup-carve/carve#7109.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options};

fn imported(input: &str) -> (String, String) {
    let carve = Carve::new();
    let result = carve
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("Djot import succeeds");
    let html = carve
        .render_tree(&result.tree, &Options::default())
        .expect("imported tree renders");
    (result.source, html)
}

#[test]
fn authored_djot_footnote_key_survives_import() {
    let (source, _) = imported("x[^a]\n\n[^a]: y\n");
    assert_eq!(source, "x[^a]\n\n[^a]: y\n");
}

#[test]
fn named_notes_keep_keys_in_quotes_and_html_attributes() {
    for (key, reference) in [("a&b", "x"), ("n-2", "x"), ("abc", "> x")] {
        let input = format!("{reference}[^{key}]\n\n[^{key}]: body\n");
        let (written, _) = imported(&input);
        assert_eq!(
            written.matches(&format!("[^{key}]")).count(),
            2,
            "{input:?}: {written:?}"
        );
    }
}

#[test]
fn djot_note_whitespace_folds_to_a_representable_key_without_loss() {
    for input in ["x[^a  b]\n\n[^a  b]: y\n", "x[^a\tb]\n\n[^a\tb]: y\n"] {
        let imported = Carve::new()
            .import_from(
                input,
                ImportFormat::Djot,
                &{
                    let mut value = ImportOptions::default();
                    value.strict_losses = true;
                    value
                },
                &LossOptions::default(),
            )
            .expect("Djot key whitespace folds without loss");
        assert_eq!(imported.source, "x[^a b]\n\n[^a b]: y\n", "{input:?}");
    }
}

#[test]
fn folded_djot_key_collision_keeps_both_notes_distinct() {
    let input = "x[^a  b] y[^a b]\n\n[^a  b]: one\n\n[^a b]: two\n";
    let (written, html) = imported(input);
    assert!(written.contains("[^1]: one"), "{written:?}");
    assert!(written.contains("[^2]: two"), "{written:?}");
    assert!(html.contains("one"), "{html}");
    assert!(html.contains("two"), "{html}");
}

#[test]
fn fallback_key_does_not_claim_an_authored_number() {
    let input = "x[^a  b] y[^a b] z[^1]\n\n[^a  b]: one\n\n[^a b]: two\n\n[^1]: three\n";
    let (written, html) = imported(input);
    assert!(written.contains("[^2]: one"), "{written:?}");
    assert!(written.contains("[^3]: two"), "{written:?}");
    assert!(written.contains("[^1]: three"), "{written:?}");
    for word in ["one", "two", "three"] {
        assert!(html.contains(word), "{html}");
    }
}

#[test]
fn comment_label_uses_next_free_number() {
    let (written, html) = imported("n[^a %% b] m[^1]\n\n[^a %% b]: x\n\n[^1]: y\n");
    assert_eq!(written, "n[^2] m[^1]\n\n[^2]: x\n\n[^1]: y\n");
    assert!(html.contains('x'), "{html}");
    assert!(html.contains('y'), "{html}");
}

#[test]
fn comment_label_avoids_authored_numbers_across_variants() {
    for authored in 1..=1000 {
        let input = format!("n[^a %% b] m[^{authored}]\n\n[^a %% b]: x\n\n[^{authored}]: y\n");
        let (written, _) = imported(&input);
        let fallback = if authored == 1 { 2 } else { 1 };
        assert!(
            written.contains(&format!("[^{fallback}]: x")),
            "{authored}: {written}"
        );
        assert!(
            written.contains(&format!("[^{authored}]: y")),
            "{authored}: {written}"
        );
    }
}

#[test]
fn note_first_referenced_inside_another_note_keeps_its_key() {
    let input = "x[^outer]\n\n[^outer]: body[^inner]\n\n[^inner]: inner body\n";
    let (written, html) = imported(input);
    assert!(written.contains("[^outer]: body[^inner]"), "{written:?}");
    assert!(written.contains("[^inner]: inner body"), "{written:?}");
    assert!(html.contains("inner body"), "{html}");
}

#[test]
fn generated_named_notes_keep_their_authored_keys() {
    for n in 0..1000 {
        let key = format!("note{n}x");
        let first = if n % 2 == 0 { "before\n\n" } else { "" };
        let again = if n % 3 == 0 {
            format!(" and again[^{key}]")
        } else {
            String::new()
        };
        let source = format!("{first}text[^{key}]{again}\n\n[^{key}]: body{n}\n");
        let (written, html) = imported(&source);
        assert_eq!(
            written.matches(&format!("[^{key}]")).count(),
            2 + usize::from(n % 3 == 0),
            "{source:?}: {written:?}"
        );
        assert!(html.contains(&format!("body{n}")), "{source:?}: {html}");
    }
}
