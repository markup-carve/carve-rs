//! Djot import, 0.1 ports: carve#7040 (the space after a braced comment),
//! carve#7042 (a refused attribute line keeps its literal quote marker),
//! carve#7045 (`[^n]:/u` defines a link, not a note), carve#7047 (a reference
//! label with an opening bracket) and carve#7053 (a note heading keeps its Djot
//! id). Sources match carve-js main byte for byte. Cites carve-rs 0.1.14
//! `tests/djot_multiline_comment_boundaries.rs` and
//! `src/djot_migrate/attribute_list_tests.rs`, and carve-php 0.1.18
//! `DjotLossReportTest.php` and `DjotFootnoteHeadingIdsTest.php`.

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
fn the_space_after_a_braced_comment_survives() {
    let (source, html) = imported("{% x %} z\n");
    assert_eq!(source, "{%%} z\n");
    assert_eq!(html.trim_end(), "<p> z</p>");
}

#[test]
fn the_space_after_a_comment_in_a_note_body_survives() {
    let (source, _) = imported("a[^n]\n\n[^n]: text\n  {% x\n  y %} z\n");
    assert_eq!(source, "a[^n]\n\n[^n]: text\n  {%%} z\n");
}

#[test]
fn a_space_without_a_comment_gets_no_marker() {
    assert_eq!(imported("[ a](u) {% x %}\n").0, "[ a](u)\n");
}

#[test]
fn a_refused_attribute_line_keeps_its_quote_marker() {
    let (source, html) = imported("> {% a\n> b %}\n");
    assert_eq!(source, "> \\{% a\n> > b %}\n");
    assert_eq!(
        html.trim_end(),
        "<blockquote><p>{% a\n&gt; b %}</p></blockquote>"
    );
}

#[test]
fn a_refused_attribute_line_in_a_list_quote_keeps_its_marker() {
    let expected = "- > \\{% a\n  > > b %}\n";
    assert_eq!(imported("- > {% a\n  > b %}\n").0, expected);
    assert_eq!(imported("- > {% a\n > b %}\n").0, expected);
}

#[test]
fn an_unfinished_attribute_block_takes_no_lazy_line() {
    assert_eq!(imported("> {% a\nb %}\n").0, "> {% a\n\nb %}\n");
}

#[test]
fn an_attribute_block_failing_before_its_end_drops_with_its_container() {
    let (source, html) = imported("{#a\n    b %}\n");
    assert_eq!(source.trim(), "");
    assert_eq!(html.trim(), "");
}

#[test]
fn a_note_label_needs_a_space_after_its_colon() {
    let (source, html) = imported("[^n]:/u\n\n[^n][^n]\n");
    assert_eq!(source, "[^n][^n]\n\n[^n]: %%\n");
    assert!(
        html.starts_with(concat!(
            "<p><a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a>",
            "<a id=\"fnref1-2\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a></p>",
        )),
        "{html}"
    );
}

#[test]
fn a_link_definition_line_holds_one_destination() {
    assert_eq!(imported("[a]: /u y\n").0, "[a]: /u y\n");
}

#[test]
fn a_reference_label_with_an_opening_bracket_resolves() {
    let (source, html) = imported("[a[b]: /u\n\n[x][a\\[b]\n");
    assert_eq!(source, "[x](/u)\n");
    assert_eq!(html.trim_end(), "<p><a href=\"/u\">x</a></p>");
    for (input, expected) in [
        ("[a[b]: /u\n\n| [x][a\\[b] |\n", "| [x](/u) |\n"),
        ("[a[b]: /u\n\n> [x][a\\[b]\n", "> [x](/u)\n"),
        ("[a[b]: /u\n\n- [x][a\\[b]\n", "- [x](/u)\n"),
    ] {
        assert_eq!(imported(input).0, expected, "{input}");
    }
}

#[test]
fn a_note_heading_keeps_its_djot_id() {
    let (source, html) = imported("# a\n\n- r[^n]\n\n  [^n]: # a\n\n# a\n");
    assert_eq!(source, "= a\n\n- r[^n]\n\n[^n]: {#a-1}\n  = a\n\n= a\n");
    assert!(html.contains("<h1 id=\"a-1\">a</h1>"), "{html}");
    assert!(html.contains("<section id=\"a-2\">"), "{html}");
}

#[test]
fn an_authored_heading_id_reserves_only_itself() {
    let (source, _) = imported("{#y}\n# a\n\n- r[^n]\n\n  [^n]: # a\n");
    assert_eq!(source, "{#y}\n= a\n\n- r[^n]\n\n[^n]: {#a}\n  = a\n");
}
