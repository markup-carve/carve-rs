//! C2-W-069, C2-W-088, C2-W-125: a pair whose content holds its own delimiter beside a brace (carve#8499).
use crate::written_source::written_as;
use carve::api::{self, ImportOptions};

#[test]
fn own_delimiter_at_the_edge_of_a_pair_takes_the_ruled_spelling() {
    for (content, behind, expected) in [
        ("{//", "", "{/\\{///}"),
        ("{/ x", "}", "{/\\{/ x/}}"),
        ("{/", "x", "{/\\{//}x"),
        ("{/{/", "/}", "{/\\{/\\{//}/}"),
        // The plain fallback escapes the marks here instead of bracing the pair (carve#8757).
        ("{/{/", "}/ A", "/\\{\\/\\{\\//\\}\\/ A"),
        ("{/", "} c", "/\\{\\//} c"),
    ] {
        for (tag, mark) in [("em", "/"), ("strong", "*")] {
            let marked = |text: &str| text.replace('/', mark);
            let html = format!(
                "<p><{tag}>{}</{tag}>{}</p>",
                marked(content),
                marked(behind)
            );
            let imported = api::import_document(&html, &ImportOptions::default()).unwrap();
            let expected = format!("{}\n", marked(expected));
            assert_eq!(written_as(&imported.source, &expected), expected, "{html}");
        }
    }
}

/// C2-W-125 case eight: the note keeps its bare opener, and the bracket that would end it early is escaped.
#[test]
fn caret_label_behind_a_definition_like_strong_is_kept() {
    let html = "<p><strong>[a]: x</strong> ^[a]<a href=\"u\">^</a>[a](u)</p>";
    let imported = api::import_document(html, &ImportOptions::default()).unwrap();
    let expected = "*\\[a]: x* ^[a\\][^](u)\\[a\\](u)\n";
    assert_eq!(written_as(&imported.source, expected), expected);
}

#[test]
fn pair_behind_an_edge_delimiter_is_kept() {
    let html = "<p><em>{//</em> ^[]<em>/x {/</em></p>";
    let imported = api::import_document(html, &ImportOptions::default()).unwrap();
    assert!(imported.diagnostics.is_empty(), "{}", imported.source);
}

/// C2-W-125 cases five and eight (carve#8535): a link whose text starts with a caret is kept behind a text note.
#[test]
fn caret_link_behind_an_escaped_note_is_kept() {
    for (before, link, behind, expected) in [
        (
            "<strong>[a]: x</strong> ",
            "^",
            "]",
            "*\\[a]: x* ^[a\\][^](u)\\]\n",
        ),
        ("", "^", "]", "^[a\\][^](u)\\]\n"),
        ("", "^b", "", "^\\[a][\\^b](u)\n"),
    ] {
        let html = format!("<p>{before}^[a]<a href=\"u\">{link}</a>{behind}</p>");
        let imported = api::import_document(&html, &ImportOptions::default()).unwrap();
        assert_eq!(imported.source, expected, "{html}");
        assert!(imported.diagnostics.is_empty(), "{html}");
    }
    let html = "<p><em>[</em> ^[a]<a href=\"u\">^b</a>[a](u)</p>";
    let imported = api::import_document(html, &ImportOptions::default()).unwrap();
    assert!(imported.diagnostics.is_empty(), "{}", imported.source);
}

/// C2-W-003: only the lost link takes the escape; a link in a note that stays pending keeps its caret bare.
#[test]
fn caret_link_in_another_item_stays_bare() {
    let html = "<ul><li>^[a]<a href=\"x\">^b</a></li><li>^[<a href=\"u\">^</a></li></ul>";
    let imported = api::import_document(html, &ImportOptions::default()).unwrap();
    assert!(imported.diagnostics.is_empty(), "{}", imported.source);
    let formatted = api::Carve::new()
        .format(&imported.source, &api::FormatOptions::default())
        .unwrap();
    assert_eq!(imported.source, formatted);
    assert!(imported.source.ends_with("^[[^](u)\n"), "{formatted}");
}
