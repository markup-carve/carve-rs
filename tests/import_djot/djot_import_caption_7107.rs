//! Ports the Rust 0.1.14 assertions in
//! `a_djot_table_caption_and_an_empty_note_body_survive_import.rs` for
//! markup-carve/carve#7107.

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
fn tab_after_djot_caption_marker_is_native_caption() {
    let (source, html) = imported("| a | b |\n\n^\tcap\n");
    assert_eq!(source, "| a | b |\n^ cap\n");
    assert_eq!(
        html,
        "<table>\n  <caption>cap</caption>\n  <tbody>\n    <tr><td>a</td><td>b</td></tr>\n  </tbody>\n</table>"
    );
}

#[test]
fn only_table_captions_take_a_tab_after_caret() {
    let (source, _) = imported("plain\n\n^\tcap\n");
    assert!(source.contains("^\tcap"), "{source:?}");
    let (source, _) = imported("| a | b |\n\n^cap\n");
    assert!(source.contains("^cap"), "{source:?}");
}

#[test]
fn generated_caption_variants_keep_the_table_association() {
    for n in 0..1000 {
        let depth = n % 4;
        let prefix = "> ".repeat(depth);
        let blank = if n % 2 == 0 {
            format!("{prefix}\n")
        } else {
            String::new()
        };
        let source =
            format!("{prefix}| a{n} | b |\n{prefix}| c | d{n} |\n{blank}{prefix}^\tcap{n}\n");
        let (written, html) = imported(&source);
        assert!(
            written.contains(&format!("^ cap{n}")),
            "{source:?}: {written:?}"
        );
        assert!(
            html.contains(&format!("<caption>cap{n}</caption>")),
            "{source:?}: {html}"
        );
        assert!(html.contains(&format!("a{n}")), "{source:?}: {html}");
    }
}
