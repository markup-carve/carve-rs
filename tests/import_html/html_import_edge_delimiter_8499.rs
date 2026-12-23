//! C2-W-069, C2-W-088, C2-W-125: a pair whose content holds its own delimiter beside a brace (carve#8499).
use carve::api::{self, ImportOptions};

#[test]
fn own_delimiter_at_the_edge_of_a_pair_takes_the_ruled_spelling() {
    for (content, behind, expected) in [
        ("{//", "", "{/\\{///}"),
        ("{/ x", "}", "{/\\{/ x/}}"),
        ("{/", "x", "{/\\{//}x"),
        ("{/{/", "/}", "{/\\{/\\{//}/}"),
        ("{/{/", "}/ A", "{/\\{/\\{//}}/ A"),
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
            assert_eq!(imported.source, format!("{}\n", marked(expected)), "{html}");
        }
    }
}

/// C2-W-125 case eight: the note keeps its bare opener, and the bracket that would end it early is escaped.
#[test]
fn caret_label_behind_a_definition_like_strong_is_kept() {
    let html = "<p><strong>[a]: x</strong> ^[a]<a href=\"u\">^</a>[a](u)</p>";
    let imported = api::import_document(html, &ImportOptions::default()).unwrap();
    assert_eq!(imported.source, "*\\[a]: x* ^[a\\][^](u)\\[a\\](u)\n");
}

#[test]
fn pair_behind_an_edge_delimiter_is_kept() {
    let html = "<p><em>{//</em> ^[]<em>/x {/</em></p>";
    let imported = api::import_document(html, &ImportOptions::default()).unwrap();
    assert!(imported.diagnostics.is_empty(), "{}", imported.source);
}
