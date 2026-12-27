//! C2-W-145: an import writes the span marks of a table from its own tree as from the JSON of that tree.

use carve::api::{self, Carve, ImportOptions, ParseOptions, TreeReadOptions, WriteOptions};

#[test]
fn marks_are_the_same_for_an_imported_and_a_supplied_tree() -> Result<(), Box<dyn std::error::Error>>
{
    let rowspan = "/children/0/children/0/children/0/children/0/rowspan";
    for (html, source, lost) in [
        (
            r#"<table><tr><th colspan="2">a</th></tr><tr><td>b</td><td>c</td></tr></table>"#,
            "|= a |= < |\n| b | c |\n",
            None,
        ),
        (
            r#"<table><tr><td rowspan="2">a</td><td>b</td></tr><tr><td>c</td></tr></table>"#,
            "| a | b |\n| ^ | c |\n",
            None,
        ),
        (
            r#"<ul><li>x<table><tr><td>a</td><td rowspan="2">b</td></tr><tr><td>*c</td></tr></table></li></ul>"#,
            "- x\n\n  | a | b |\n  | *c | ^ |\n",
            None,
        ),
        (
            r#"<table><tr><td rowspan="2" colspan="2">a</td><td>b</td></tr><tr><td>c</td></tr></table>"#,
            "| a | < | b |\n| c |\n",
            Some(rowspan),
        ),
    ] {
        let imported = api::import_document(html, &ImportOptions::default())?;
        let tree = api::decode_tree(
            &api::encode_tree(&imported.tree),
            &TreeReadOptions::default(),
        )?;
        let supplied = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
        assert_eq!(imported.source, source, "{html}");
        assert_eq!(supplied.source, source, "{html}");
        for entries in [&imported.diagnostics, &supplied.diagnostics] {
            let paths: Vec<_> = entries.iter().map(|entry| entry.path.as_deref()).collect();
            assert_eq!(
                paths,
                lost.map_or_else(Vec::new, |path| vec![Some(path)]),
                "{html}"
            );
        }
    }
    Ok(())
}

#[test]
fn a_mark_in_a_supplied_tree_leaves_an_anonymous_tab_as_it_is()
-> Result<(), Box<dyn std::error::Error>> {
    let source = ":::: tabs\n{.tab}\n::: \"A\"\nx\n:::\n::::\n\n| y | z |\n";
    let parsed = api::parse_with_layout(source, &ParseOptions::default())?;
    let wire = api::encode_tree(&parsed.tree)
        .replace("\"x\"", "\"edited\"")
        .replacen(
            "\"type\":\"table_cell\"",
            "\"type\":\"table_cell\",\"colspan\":2",
            1,
        )
        .replace("\"columns\":[", "\"columns\":[{\"type\":\"table_column\"},");
    let mut options = WriteOptions::default();
    options.layout = Some(parsed.layout);
    options.extensions = vec!["carve.tabs".parse()?];
    let tree = api::decode_tree(&wire, &TreeReadOptions::default())?;
    let written = Carve::new().write_with_diagnostics(&tree, &options)?;
    assert_eq!(
        written.source,
        ":::: tabs\n{.tab}\n::: \"A\"\nedited\n:::\n::::\n\n| y | < | z |\n"
    );
    assert!(written.diagnostics.is_empty(), "{:?}", written.diagnostics);
    Ok(())
}

/// C2-M-039: an HTML integer may start with any ASCII whitespace, a form feed included.
#[test]
fn a_span_behind_a_form_feed_is_read() -> Result<(), Box<dyn std::error::Error>> {
    let html = "<table><tr><td colspan=\"&#12;2\">x<td>y</tr></table>";
    let imported = api::import_document(html, &ImportOptions::default())?;
    assert_eq!(imported.source, "| x | < | y |\n");
    Ok(())
}
