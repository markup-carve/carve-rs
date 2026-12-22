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
