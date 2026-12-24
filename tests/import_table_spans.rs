//! C2-W-145: an import writes the span marks of a table from its own tree as from the JSON of that tree.

use carve::api::{self, Carve, ImportOptions, TreeReadOptions, WriteOptions};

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
