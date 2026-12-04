//! C2-M-116 (carve#7157, carve-rs#5058): an HTML item or description left
//! with no block holds the empty line comment of `- %%`, ported from carve-js#5942.

use carve::api::{ImportOptions, import_document};

fn import(html: &str, list_table: bool) -> carve::api::Imported {
    let opts = {
        let mut value = ImportOptions::default();
        value.list_table = list_table;
        value
    };
    import_document(html, &opts).expect("HTML import")
}

fn codes(got: &carve::api::Imported) -> Vec<&str> {
    got.diagnostics.iter().map(|d| d.code.as_str()).collect()
}

#[test]
fn empty_item_or_description_holds_the_empty_comment() {
    let cases = [
        ("<ul>\n<li></li>\n</ul>", "- %%\n"),
        ("<ol><li></li><li>a</li></ol>", ". %%\n. a\n"),
        ("<ul><li><p></p></li></ul>", "- %%\n"),
        ("<ul><li id=\"x\"></li></ul>", "-{#x} %%\n"),
        ("<ul><li><ul><li></li></ul></li></ul>", "- - %%\n"),
        ("<ul><li> </li><li>b</li></ul>", "- %%\n- b\n"),
        ("<dl><dt>a</dt><dd></dd></dl>", ":: a\n: %%\n"),
        ("<ul><li><input type=\"checkbox\"></li></ul>", "- [ ] %%\n"),
    ];
    for (input, want) in cases {
        let got = import(input, false);
        assert_eq!(got.source, want, "{input:?}");
        assert!(codes(&got).is_empty(), "{input:?}: {:?}", codes(&got));
    }
}

#[test]
fn item_emptied_by_a_dropped_template_holds_the_empty_comment() {
    let got = import("<ul><li><template>x</template></li></ul>", false);
    assert_eq!(got.source, "- %%\n");
    assert_eq!(codes(&got), ["import-element-dropped"]);
    let got = import("<dl><dt>a</dt><dd><template>x</template></dd></dl>", false);
    assert_eq!(got.source, ":: a\n: %%\n");
}

#[test]
fn item_whose_only_block_is_a_dropped_list_holds_the_empty_comment() {
    let got = import("<ul><li><ul></ul></li></ul>", false);
    assert_eq!(got.source, "- %%\n");
    assert_eq!(codes(&got), ["import-structure-repaired"]);
}

#[test]
fn empty_item_in_a_list_table_cell_holds_the_empty_comment() {
    let input = "<table><tr><td><ul><li></li></ul><p>b</p></td></tr></table>";
    assert_eq!(
        import(input, true).source,
        "::: list-table\n- - - %%\n\n    b\n:::\n"
    );
    let cell = carve::api::encode_tree_with(&import(input, false).tree, {
        let mut value = carve::api::EncodeOptions::default();
        value.positions = false;
        value
    });
    assert!(
        cell.contains(
            r#"{"children":[{"form":"line","type":"comment","value":""}],"type":"list_item"}"#
        ),
        "{cell}"
    );
}
