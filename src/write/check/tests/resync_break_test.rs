use super::*;

#[test]
fn aligned_break_fields_are_checked_after_an_earlier_loss() {
    let expected = [
        serde_json::json!({"type":"text","value":"before"}),
        serde_json::json!({"type":"soft_break","dir":"rtl"}),
        serde_json::json!({"type":"text","value":"after"}),
    ];
    let actual = [
        serde_json::json!({"type":"text","value":"different"}),
        serde_json::json!({"type":"soft_break","pos":{"startLine":1,"endLine":2,"startColumn":7,"endColumn":1,"startOffset":6,"endOffset":7}}),
        serde_json::json!({"type":"text","value":"after"}),
    ];
    let owner = serde_json::json!({"type":"paragraph"});
    let nodes: Vec<_> = expected.iter().map(V::Json).collect();
    let pool = typed_arena::Arena::new();
    let mut writer = Writer::new(&pool, false);
    let mut check = Check::default();
    compare_inlines(
        &mut writer,
        &mut check,
        &nodes,
        Arr::Json(&actual),
        V::Json(&owner),
    );
    assert!(check.losses.iter().any(|(node, field)| {
        id(*node) == id(V::Json(&expected[1])) && field.as_deref() == Some("dir")
    }));
}
