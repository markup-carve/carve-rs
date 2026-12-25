use carve::api::{self, Carve, WriteOptions};
use serde_json::{Value, json};

fn written(caption: &Value) -> (String, Vec<String>) {
    let input = json!({"type":"document","astVersion":"3.0","children":[{
        "type":"paragraph","role":"image",
        "children":[{"type":"image","src":"i","alt":"x"}],
        "caption":caption
    }]});
    let tree = api::decode_tree(&input.to_string(), &api::TreeReadOptions::default()).unwrap();
    let written = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    (
        written.source,
        written
            .diagnostics
            .iter()
            .map(|d| format!("{} {}", d.code, d.path.as_deref().unwrap_or("")))
            .collect(),
    )
}

#[test]
fn empty_nested_formatting_is_lost_with_its_caption() {
    let (source, losses) = written(
        &json!({"type":"caption","children":[{"type":"paragraph","children":[
            {"type":"subscript","children":[{"type":"insert","children":[{"type":"strong","children":[]}]}]}
        ]}]}),
    );
    assert_eq!(source, "![x](i)\n");
    assert_eq!(
        losses,
        [
            "structure-unspellable /children/0/caption",
            "structure-unspellable /children/0/caption/children/0/children/0",
        ]
    );
}

#[test]
fn quoted_caption_tab_names_quote_and_paragraph() {
    let (source, losses) = written(
        &json!({"type":"caption","children":[{"type":"block_quote","children":[
            {"type":"paragraph","children":[{"type":"code","value":"c"},{"type":"text","value":"\t"}]}
        ]}]}),
    );
    assert_eq!(source, "![x](i)\n^ `c`\n");
    assert_eq!(
        losses,
        [
            "structure-unspellable /children/0/caption/children/0",
            "structure-unspellable /children/0/caption/children/0/children/0",
        ]
    );
}

#[test]
fn adjacent_caption_texts_name_both_values() {
    let (source, losses) = written(
        &json!({"type":"caption","children":[{"type":"paragraph","children":[
            {"type":"text","value":"\t"},{"type":"text","value":" b"}
        ]}]}),
    );
    assert_eq!(source, "![x](i)\n^ \t b\n");
    assert_eq!(
        losses,
        [
            "field-unspellable /children/0/caption/children/0/children/0/value",
            "field-unspellable /children/0/caption/children/0/children/1/value",
        ]
    );
}
