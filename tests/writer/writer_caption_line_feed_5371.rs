use carve::api::{self, Carve, WriteOptions};
use serde_json::json;

#[test]
fn lost_caption_paragraph_still_reports_its_text_line_feed() {
    let input = json!({"type":"document","astVersion":"3.0","children":[{
        "type":"paragraph","role":"image","children":[{"type":"image","src":"i","alt":"x"}],
        "caption":{"type":"caption","children":[{"type":"div","children":[
            {"type":"paragraph","children":[{"type":"text","value":"l\nm"},{"type":"image","src":"j","alt":"y"}]},
            {"type":"thematic_break"}
        ]}]}
    }]});
    let tree = api::decode_tree(&input.to_string(), &api::TreeReadOptions::default()).unwrap();
    let written = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    assert_eq!(written.output, "![x](i)\n^ l\n  m![y](j)\n");
    let losses: Vec<_> = written
        .diagnostics
        .iter()
        .map(|d| format!("{} {}", d.code, d.path.as_deref().unwrap_or("")))
        .collect();
    assert_eq!(
        losses,
        [
            "structure-unspellable /children/0/caption/children/0",
            "structure-unspellable /children/0/caption/children/0/children/0",
            "field-unspellable /children/0/caption/children/0/children/0/children/0/value",
            "structure-unspellable /children/0/caption/children/0/children/1",
        ]
    );
}
