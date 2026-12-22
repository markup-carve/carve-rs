use carve::api::{Carve, TreeReadOptions, WriteOptions, decode_tree};
use serde_json::{Value, json};

fn write(tree: &Value) -> (String, Vec<String>) {
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default()).unwrap();
    let written = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    let losses = written
        .diagnostics
        .iter()
        .map(|entry| format!("{} {}", entry.code, entry.path.as_deref().unwrap_or("")))
        .collect();
    (written.source, losses)
}

#[test]
fn a_language_is_lost_at_its_field() {
    let tree = json!({"astVersion":"3.0","type":"document","children":[
        {"type":"snippet_definition","name":"x","children":[
            {"type":"text","value":"Hello","lang":"de"}]},
        {"type":"snippet_use","name":"x","mode":"block"}
    ]});
    let (source, losses) = write(&tree);
    assert_eq!(source, "{$x}: Hello\n\n{{ $x }}\n");
    assert_eq!(losses, ["field-unspellable /children/0/children/0/lang"]);
}

#[test]
fn escaped_text_loses_its_language_at_the_field() {
    for value in [r"Hello\!", r"Hello\ ", r"Hello\`"] {
        let mut tree = json!({"astVersion":"3.0","type":"document","children":[
            {"type":"snippet_definition","name":"x","children":[
                {"type":"text","value":value,"lang":"de"}]},
            {"type":"snippet_use","name":"x","mode":"block"}
        ]});
        let (source, losses) = write(&tree);
        tree["children"][0]["children"][0] = json!({"type":"text","value":value});
        let (plain, mut others) = write(&tree);
        others.push("field-unspellable /children/0/children/0/lang".to_string());
        assert_eq!((source, losses), (plain, others), "{value}");
    }
}

#[test]
fn later_surviving_text_names_its_own_lost_field() {
    let tree = json!({"astVersion":"3.0","type":"document","children":[
        {"type":"snippet_definition","name":"x","children":[
            {"type":"text","value":"A","dir":"rtl"},
            {"type":"strong","children":[{"type":"text","value":"B"}]},
            {"type":"text","value":"C","dir":"rtl"}]},
        {"type":"snippet_use","name":"x","mode":"block"}
    ]});
    let (_, losses) = write(&tree);
    assert_eq!(
        losses,
        [
            "field-unspellable /children/0/children/0/dir",
            "field-unspellable /children/0/children/2/dir",
        ]
    );
}

#[test]
fn surviving_nested_text_attributes_have_field_paths() {
    for (field, value) in [
        ("lang", json!("de")),
        ("dir", json!("rtl")),
        ("attrs", json!({"classes":["cue"]})),
    ] {
        let mut text = json!({"type":"text","value":"Hello"});
        text[field] = value;
        for nested in [false, true] {
            let inline = if nested {
                json!({"type":"strong","children":[text.clone()]})
            } else {
                text.clone()
            };
            let tree = json!({"astVersion":"3.0","type":"document","children":[
                {"type":"snippet_definition","name":"x","children":[inline]},
                {"type":"snippet_use","name":"x","mode":"block"}
            ]});
            let (_, losses) = write(&tree);
            assert!(
                losses
                    .iter()
                    .all(|loss| loss.starts_with("field-unspellable ")),
                "{field} {nested}: {losses:?}"
            );
            assert!(!losses.is_empty(), "{field} {nested}");
        }
    }
}

#[test]
fn snippet_text_field_family_keeps_field_level_losses() {
    let names = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"];
    let values = [
        "A", "Bee", "Cat", "Dog", "Elm", "Fox", "Go", "Hat", "Ink", "Jam",
    ];
    let mut checked = 0;
    for name in names {
        for value in values {
            for (field, field_value) in [
                ("lang", json!("de")),
                ("dir", json!("rtl")),
                ("attrs", json!({"classes":["cue"]})),
            ] {
                for nested in [false, true] {
                    for leading in [false, true] {
                        let mut text = json!({"type":"text","value":value});
                        text[field] = field_value.clone();
                        let inline = if nested {
                            json!({"type":"strong","children":[text]})
                        } else {
                            text
                        };
                        let mut children = Vec::new();
                        if leading {
                            children.push(json!({"type":"paragraph","children":[{"type":"text","value":"Before"}]}));
                        }
                        children.push(
                            json!({"type":"snippet_definition","name":name,"children":[inline]}),
                        );
                        children.push(json!({"type":"snippet_use","name":name,"mode":"block"}));
                        let tree =
                            json!({"astVersion":"3.0","type":"document","children":children});
                        let (_, losses) = write(&tree);
                        assert!(!losses.is_empty(), "{field} {nested} {leading}: {tree}");
                        assert!(
                            losses
                                .iter()
                                .all(|loss| loss.starts_with("field-unspellable ")),
                            "{field} {nested} {leading}: {losses:?}"
                        );
                        checked += 1;
                    }
                }
            }
        }
    }
    assert_eq!(checked, 1_200);
}

#[test]
fn escaped_or_empty_text_loses_its_direction_at_the_field() {
    let partial = json!({"astVersion":"3.0","type":"document","children":[
        {"type":"snippet_definition","name":"x","children":[
            {"type":"emphasis","children":[{"type":"text","value":"/{/[","dir":"rtl"}]}]},
        {"type":"snippet_use","name":"x","mode":"block"}
    ]});
    let (_, losses) = write(&partial);
    assert_eq!(
        losses,
        ["field-unspellable /children/0/children/0/children/0/dir"]
    );

    let empty = json!({"astVersion":"3.0","type":"document","children":[
        {"type":"snippet_definition","name":"x","children":[
            {"type":"text","value":"","dir":"rtl"},
            {"type":"text","value":"z"}]},
        {"type":"snippet_use","name":"x","mode":"block"}
    ]});
    let (source, losses) = write(&empty);
    assert_eq!(source, "{$x}: z\n\n{{ $x }}\n");
    assert_eq!(losses, ["field-unspellable /children/0/children/0/dir"]);
}

#[test]
fn sibling_diagnostics_follow_the_repaired_rust_source() {
    // Rust escapes the first sibling so its strong node survives; the second
    // spelling loses the strong node. Attribute loss follows each readback.
    let inputs = [
        (
            "/*/",
            "/",
            vec!["field-unspellable /children/0/children/1/children/0/lang"],
        ),
        (
            "/a|*:/",
            "/_/ :a",
            vec!["field-unspellable /children/0/children/1/children/0/lang"],
        ),
    ];
    for (before, value, expected) in inputs {
        let tree = json!({"astVersion":"3.0","type":"document","children":[
            {"type":"snippet_definition","name":"x","children":[
                {"type":"text","value":before},
                {"type":"strong","children":[{"type":"text","value":value,"lang":"de"}]}]},
            {"type":"snippet_use","name":"x","mode":"block"}
        ]});
        let (_, losses) = write(&tree);
        assert_eq!(losses, expected, "{before}");
    }
}

#[test]
fn changed_sibling_beside_direction_keeps_both_diagnostics() {
    let tree = json!({"astVersion":"3.0","type":"document","children":[
        {"type":"snippet_definition","name":"x","children":[
            {"type":"text","value":"/*/"},
            {"type":"emphasis","children":[{"type":"text","value":"a/]]","dir":"rtl"}]}]},
        {"type":"snippet_use","name":"x","mode":"block"}
    ]});
    let (_, losses) = write(&tree);
    assert_eq!(
        losses,
        ["field-unspellable /children/0/children/1/children/0/dir"]
    );
}

#[test]
fn later_changed_sibling_follows_earlier_field_loss() {
    let tree = json!({"astVersion":"3.0","type":"document","children":[
        {"type":"snippet_definition","name":"x","children":[
            {"type":"emphasis","children":[{"type":"text","value":"Hello","dir":"rtl"}]},
            {"type":"text","value":"/*/"},
            {"type":"strong","children":[{"type":"text","value":"/","lang":"de"}]}]},
        {"type":"snippet_use","name":"x","mode":"block"}
    ]});
    let (_, losses) = write(&tree);
    assert_eq!(
        losses,
        [
            "field-unspellable /children/0/children/0/children/0/dir",
            "field-unspellable /children/0/children/2/children/0/lang",
        ]
    );
}
