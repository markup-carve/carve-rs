//! Djot import, 0.1 ports: carve#7034 (an escaped reference label matches its
//! definition), carve#7033 (`![^a]` is a note reference after a literal `!`)
//! and carve#7030 (an attribute block ending a container passes to the next
//! block and takes no lazy line). An emptied note stays as `[^n]: %%`, as
//! carve-js writes it. Cites carve-php 0.1.18
//! `DjotReferenceLayoutTest.php`, `DjotImageReferenceKeysTest.php` and
//! `ADjotListWithAnInvisibleLeadStaysOneListTest.php`.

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
fn an_escaped_reference_label_keeps_its_table_link() {
    let (source, html) = imported("[a[b|c]: /u\n\n| [x][a\\[b\\|c] |\n");
    assert_eq!(source, "| [x](/u) |\n");
    assert_eq!(
        html,
        "<table>\n  <tbody>\n    <tr><td><a href=\"/u\">x</a></td></tr>\n  </tbody>\n</table>"
    );
}

#[test]
fn an_escaped_label_matches_outside_tables_too() {
    assert_eq!(imported("[a|b]: /u\n\n[x][a\\|b]\n").0, "[x](/u)\n");
}

#[test]
fn a_note_reference_after_a_bang_keeps_its_note() {
    let (source, html) = imported("![^a][]\n\n[^a]: note\n");
    assert_eq!(source, "\\![^a][]\n\n[^a]: note\n");
    assert!(
        html.starts_with(concat!(
            "<p>!<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a>[]</p>\n",
            "<section role=\"doc-endnotes\""
        )),
        "{html}"
    );
}

#[test]
fn a_list_item_with_an_invisible_lead_keeps_its_class_and_body() {
    let (source, html) = imported("- a\n\n- b\n\n- [^n]: {.c}\n  foo\n");
    // carve#7402: the note closes before `foo`, so `{.c}` stays in it and is dropped.
    assert_eq!(source, "- a\n\n- b\n\n- foo\n\n[^n]: %%\n");
    assert_eq!(
        html,
        "<ul>\n  <li><p>a</p></li>\n  <li><p>b</p></li>\n  <li><p>foo</p></li>\n</ul>"
    );
}

/// carve#7402: attributes ending a container stay in it and are dropped.
#[test]
fn attributes_ending_a_container_are_dropped() {
    assert_eq!(imported("[^n]: {.c}\nfoo\n").0, "[^n]: %%\n\nfoo\n");
    assert_eq!(imported("> {.c}\nfoo\n").0, ">\n\nfoo\n");
    assert_eq!(imported("- {.c}\n- foo\n").0, "- %%\n- foo\n");
    assert_eq!(imported("[^n]: {.c}\n# h\n").0, "[^n]: %%\n\n= h\n");
}

#[test]
fn a_paragraph_in_a_container_still_takes_a_lazy_line() {
    assert_eq!(imported("> a\n> {.c}\nfoo\n").0, "> a\n> foo\n");
    assert_eq!(imported("- a\n  {.c}\nfoo\n").0, "- a\n  foo\n");
}

#[test]
fn nested_containers_follow_the_innermost_open_block() {
    assert_eq!(imported("- > {.c}\nfoo\n").0, "- >\n\nfoo\n");
    assert_eq!(imported("- > a\n    {.c}\nfoo\n").0, "- > a\n\nfoo\n");
    assert_eq!(imported("> > a\n> > {.c}\nfoo\n").0, "> > a\n> > foo\n");
    assert_eq!(
        imported("- [^n]: a\n        {.c}\nfoo\n\nr[^n]\n").0,
        "- %%\n\n[^n]: a\n  foo\n\nr[^n]\n"
    );
}
