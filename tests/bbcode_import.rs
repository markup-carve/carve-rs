use carve::api::{self, Error, ImportFormat, ImportOptions};

fn import(input: &str) -> api::Imported {
    let mut options = ImportOptions::default();
    options.from = ImportFormat::Bbcode;
    api::import_document(input, &options).unwrap()
}

#[test]
fn basic_inline_bbcode_uses_common_import_result() {
    let imported = import("[b]bold[/b] [i]em[/i] [u]under[/u] [s]strike[/s]");
    let tree = api::encode_tree(&imported.tree);
    for kind in ["strong", "emphasis", "underline", "strike"] {
        assert!(tree.contains(&format!("\"type\":\"{kind}\"")), "{tree}");
    }
    assert!(!imported.source.is_empty());
}

#[test]
fn bbcode_stray_closer_is_literal_and_input_is_bounded() {
    let imported = import("a[/b]b");
    assert!(api::encode_tree(&imported.tree).contains("[/b]"));
    let mut options = ImportOptions::default();
    options.from = ImportFormat::Bbcode;
    assert!(api::import_document(&"x".repeat(262_145), &options).is_err());
}

#[test]
fn protected_code_keeps_nested_marks() {
    let imported = import("[code=js][b]x[/b][/code]");
    let tree = api::encode_tree(&imported.tree);
    assert!(tree.contains("[b]x[/b]"), "{tree}");
}

#[test]
fn list_and_table_use_native_structure() {
    let list = import("[list][*]a[*]b[/list]");
    let tree = api::encode_tree(&list.tree);
    assert!(tree.contains("\"type\":\"list\""), "{tree}");
    assert_eq!(tree.matches("\"type\":\"list_item\"").count(), 2, "{tree}");
    let table = import("[table][tr][th]H[/th][/tr][tr][td]x[/td][/tr][/table]");
    let tree = api::encode_tree(&table.tree);
    assert!(tree.contains("\"type\":\"table\""), "{tree}");
    assert!(table.source.contains("|= H"), "{}", table.source);
}

#[test]
fn strict_unknown_tag_and_html_only_options_refuse() {
    let mut options = ImportOptions::default();
    options.from = ImportFormat::Bbcode;
    options.strict_losses = true;
    assert!(matches!(
        api::import_document("[widget]x[/widget]", &options),
        Err(Error::Render { .. })
    ));
    options.strict_losses = false;
    options.raw_html = true;
    assert!(matches!(
        api::import_document("x", &options),
        Err(Error::Option { .. })
    ));
}

#[test]
fn multibyte_crossing_input_limit_is_refused() {
    let mut options = ImportOptions::default();
    options.from = ImportFormat::Bbcode;
    let input = format!("{}é", "\n".repeat(262_143));
    assert_eq!(input.len(), 262_145);
    assert!(matches!(
        api::import_document(&input, &options),
        Err(Error::ImportInput { .. })
    ));
}
