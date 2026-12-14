//! The mapped-mark identity contract shared with the Tiptap editor kit.

use std::sync::Arc;

use carve::api::ast;
use carve::api::prosemirror::{
    Callback, Declared, FromTree, Mapping, Placement, PmNode, ProseMirrorOptions, ToTree,
    from_prosemirror, to_prosemirror,
};
use carve::api::{self, EncodeOptions, ParseOptions, WriteOptions};
use serde_json::{Value, json};

fn options() -> ProseMirrorOptions {
    let mut options = ProseMirrorOptions::default();
    options.mapping = Mapping::from_json(&json!({"marks": {
        "textStyle": {"as": "span", "class": "text-style", "attributes": ["color"]},
        "comment": {"as": "span", "class": "comment", "attributes": ["thread"]}
    }}))
    .expect("mapping");
    options
}

fn source(doc: &Value, options: &ProseMirrorOptions) -> String {
    let carve = api::Carve::new();
    let saved = from_prosemirror(&carve, doc, options).expect("save");
    carve
        .write(&saved.tree, &WriteOptions::default())
        .expect("write")
}

fn tree_value(tree: &api::Tree) -> Value {
    let mut encode = EncodeOptions::default();
    encode.positions = false;
    let mut value: Value =
        serde_json::from_str(&api::encode_tree_with(tree, encode)).expect("tree JSON");
    strip_positions(&mut value);
    value
}

fn strip_positions(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.remove("srcByteLength");
            map.remove("segments");
            for child in map.values_mut() {
                strip_positions(child);
            }
        }
        Value::Array(children) => children.iter_mut().for_each(strip_positions),
        _ => {}
    }
}

fn round_trip(input: &str, options: &ProseMirrorOptions) {
    let tree = api::parse(input, &ParseOptions::default()).expect("parse");
    let loaded = to_prosemirror(&tree, options).expect("load");
    let editor: Value = serde_json::from_str(&loaded.json()).expect("editor JSON");
    let saved = from_prosemirror(&api::Carve::new(), &editor, options).expect("save");
    assert_eq!(tree_value(&saved.tree), tree_value(&tree), "{input}");
    let rewritten = source(&editor, options);
    let loaded_again = to_prosemirror(
        &api::parse(&rewritten, &ParseOptions::default()).expect("reparse"),
        options,
    )
    .expect("reload");
    let editor_again: Value = serde_json::from_str(&loaded_again.json()).expect("editor JSON");
    assert_eq!(source(&editor_again, options), rewritten, "{input}");
}

#[test]
fn loaded_host_marks_keep_identity_and_depth_in_all_nestings() {
    let options = options();
    for input in [
        "note [*marked*]{.text-style color=#c00} end\n",
        "[a]{.text-style color=red}[b]{.text-style color=red}\n",
        "[[x]{.text-style color=red}]{.comment thread=1}\n",
        "[[x]{.comment thread=1}]{.text-style color=red}\n",
        "[/x/]{.text-style color=#c00}\n",
        "*/[x]{.text-style color=#c00}/*\n",
    ] {
        round_trip(input, &options);
    }
    let tree = api::parse(
        "[[x]{.text-style color=red}]{.comment thread=1}\n",
        &ParseOptions::default(),
    )
    .expect("parse");
    let doc: Value =
        serde_json::from_str(&to_prosemirror(&tree, &options).expect("load").json()).expect("JSON");
    for mark in doc["content"][0]["content"][0]["marks"]
        .as_array()
        .expect("marks")
    {
        assert!(mark["attrs"]["carve"]["$id"].is_number());
        assert!(mark["attrs"]["carve"]["$depth"].is_number());
    }
}

#[test]
fn mapping_flag_does_not_change_host_mark_metadata() {
    let original = options();
    let tree = api::parse("[x]{.text-style color=red}\n", &ParseOptions::default()).expect("parse");
    let expected = to_prosemirror(&tree, &original).expect("load").json();
    for flag in [false, true] {
        let mut options = original.clone();
        options.mapping = Mapping::from_json(&json!({"marks": {"textStyle": {
            "as": "span", "class": "text-style", "attributes": ["color"], "carve": flag
        }}}))
        .expect("mapping");
        assert_eq!(
            to_prosemirror(&tree, &options).expect("load").json(),
            expected
        );
    }
}

#[test]
fn callback_host_marks_receive_metadata_without_an_opt_in() {
    let to_tree: ToTree = Arc::new(|_, _| Ok(ast::Node::Span(Box::default())));
    let from_tree: FromTree = Arc::new(|node, _| {
        if !matches!(node, ast::Node::Span(_)) {
            return Ok(None);
        }
        let mut mark = PmNode::new("textStyle");
        mark.attrs = Some([("color".into(), json!("red"))].into());
        Ok(Some(mark))
    });
    let mut options = ProseMirrorOptions::default();
    options
        .mapping
        .marks
        .push(("textStyle".into(), Callback::new(to_tree, from_tree).into()));
    let tree = api::parse("[x]{.text-style color=red}\n", &ParseOptions::default()).expect("parse");
    let doc: Value =
        serde_json::from_str(&to_prosemirror(&tree, &options).expect("load").json()).expect("JSON");
    let metadata = &doc["content"][0]["content"][0]["marks"][0]["attrs"]["carve"];
    assert!(metadata["$id"].is_number());
    assert_eq!(metadata["$depth"], 0);
}

#[test]
fn a_mark_mapping_cannot_claim_the_reserved_carve_attribute() {
    let json_mapping = json!({"marks": {"textStyle": {
        "as": "span", "class": "text-style", "attributes": ["carve"]
    }}});
    let error = Mapping::from_json(&json_mapping).expect_err("reserved metadata attribute");
    assert!(
        error
            .to_string()
            .contains("attribute \"carve\": it is reserved for source metadata")
    );

    let mut entry = Declared::new(Placement::Inline, "text-style");
    entry.attributes.push("carve".into());
    let mut mapping = Mapping::default();
    mapping.marks.push(("textStyle".into(), entry.into()));
    assert!(mapping.check().is_err());
}

#[test]
fn callback_mark_cannot_replace_scalar_carve_attribute() {
    let to_tree: ToTree = Arc::new(|_, _| Ok(ast::Node::Span(Box::default())));
    let from_tree: FromTree = Arc::new(|node, _| {
        if !matches!(node, ast::Node::Span(_)) {
            return Ok(None);
        }
        let mut mark = PmNode::new("textStyle");
        mark.attrs = Some([("carve".into(), json!("foo"))].into());
        Ok(Some(mark))
    });
    let mut options = ProseMirrorOptions::default();
    options
        .mapping
        .marks
        .push(("textStyle".into(), Callback::new(to_tree, from_tree).into()));
    let tree = api::parse("[x]{.text-style}\n", &ParseOptions::default()).expect("parse");
    let error = to_prosemirror(&tree, &options).expect_err("scalar carve must be rejected");
    assert!(
        error
            .to_string()
            .contains("the mark \"textStyle\" cannot use a scalar \"carve\" attribute")
    );
}

#[test]
fn callback_null_carve_attribute_receives_metadata() {
    let to_tree: ToTree = Arc::new(|_, _| Ok(ast::Node::Span(Box::default())));
    let from_tree: FromTree = Arc::new(|node, _| {
        if !matches!(node, ast::Node::Span(_)) {
            return Ok(None);
        }
        let mut mark = PmNode::new("textStyle");
        mark.attrs = Some([("carve".into(), Value::Null)].into());
        Ok(Some(mark))
    });
    let mut options = ProseMirrorOptions::default();
    options
        .mapping
        .marks
        .push(("textStyle".into(), Callback::new(to_tree, from_tree).into()));
    let tree = api::parse("[x]{.text-style}\n", &ParseOptions::default()).expect("parse");
    let doc: Value =
        serde_json::from_str(&to_prosemirror(&tree, &options).expect("load").json()).expect("JSON");
    let metadata = &doc["content"][0]["content"][0]["marks"][0]["attrs"]["carve"];
    assert!(metadata["$id"].is_number());
    assert_eq!(metadata["$depth"], 0);
}

#[test]
fn loaded_mark_identity_uses_only_saved_editor_attributes() {
    let mut options = options();
    if let carve::api::prosemirror::MappingEntry::Declared(entry) = &mut options.mapping.marks[0].1
    {
        entry.ignored_attributes.push("displayColor".into());
    }
    let host = json!({"type":"doc","content":[{"type":"paragraph","content":[
        {"type":"text","text":"a","marks":[{"type":"textStyle","attrs":{
            "color":"red","displayColor":"red","carve":{"$id":1,"$depth":0}}}]},
        {"type":"text","text":"b","marks":[{"type":"textStyle","attrs":{
            "color":"red","displayColor":"blue","carve":{"$id":1,"$depth":0}}}]}
    ]}]});
    assert_eq!(source(&host, &options), "[ab]{.text-style color=red}\n");

    let link = json!({"type":"doc","content":[{"type":"paragraph","content":[
        {"type":"text","text":"a","marks":[{"type":"link","attrs":{
            "href":"https://a.example","target":"_blank","carve":{"$id":1,"$depth":0}}}]},
        {"type":"text","text":"b","marks":[{"type":"link","attrs":{
            "href":"https://a.example","target":"_self","rel":"noreferrer",
            "carve":{"$id":1,"$depth":0}}}]}
    ]}]});
    assert_eq!(source(&link, &options), "[ab](https://a.example)\n");

    let normalized = json!({"type":"doc","content":[{"type":"paragraph","content":[
        {"type":"text","text":"a","marks":[{"type":"textStyle","attrs":{
            "color":1,"carve":{"$id":1,"$depth":0}}}]},
        {"type":"text","text":"b","marks":[{"type":"textStyle","attrs":{
            "color":"1","displayColor":null,"carve":{"$id":1,"$depth":0}}}]}
    ]}]});
    assert_eq!(source(&normalized, &options), "[ab]{.text-style color=1}\n");
}

#[test]
fn callback_ignored_attributes_do_not_split_a_loaded_span() {
    let to_tree: ToTree = Arc::new(|_, _| Ok(ast::Node::Span(Box::default())));
    let from_tree: FromTree = Arc::new(|_, _| Ok(None));
    let mut callback = Callback::new(to_tree, from_tree);
    callback.ignored_attributes.push("displayColor".into());
    let mut options = ProseMirrorOptions::default();
    options
        .mapping
        .marks
        .push(("textStyle".into(), callback.into()));
    let doc = json!({"type":"doc","content":[{"type":"paragraph","content":[
        {"type":"text","text":"a","marks":[{"type":"textStyle","attrs":{
            "displayColor":"red","carve":{"$id":1,"$depth":0}}}]},
        {"type":"text","text":"b","marks":[{"type":"textStyle","attrs":{
            "displayColor":"blue","carve":{"$id":1,"$depth":0}}}]}
    ]}]});
    assert_eq!(source(&doc, &options), "[ab]{}\n");
}

#[test]
fn legacy_host_depth_and_partial_edits_follow_the_ruled_contract() {
    let options = options();
    let old = json!({"type":"doc","content":[{"type":"paragraph","content":[
        {"type":"text","text":"x","marks":[
            {"type":"textStyle","attrs":{"color":"red"}},
            {"type":"bold","attrs":{"carve":{"$id":1,"$depth":1}}}
        ]}
    ]}]});
    assert_eq!(source(&old, &options), "[*x*]{.text-style color=red}\n");
    let float_depth = json!({"type":"doc","content":[{"type":"paragraph","content":[
        {"type":"text","text":"x","marks":[
            {"type":"textStyle","attrs":{"color":"red"}},
            {"type":"bold","attrs":{"carve":{"$id":1,"$depth":0.0}}}
        ]}
    ]}]});
    assert_eq!(
        source(&float_depth, &options),
        "*[x]{.text-style color=red}*\n"
    );
    let edited = json!({"type":"doc","content":[{"type":"paragraph","content":[
        {"type":"text","text":"a","marks":[{"type":"link","attrs":{
            "href":"https://a.example","carve":{"$id":1,"$depth":0}}}]},
        {"type":"text","text":"b","marks":[{"type":"link","attrs":{
            "href":"https://b.example","carve":{"$id":1,"$depth":0}}}]}
    ]}]});
    assert_eq!(
        source(&edited, &options),
        "[a](https://a.example)[b](https://b.example)\n"
    );
    let recolored = json!({"type":"doc","content":[{"type":"paragraph","content":[
        {"type":"text","text":"a","marks":[{"type":"textStyle","attrs":{
            "color":"red","carve":{"$id":1,"$depth":0}}}]},
        {"type":"text","text":"b","marks":[{"type":"textStyle","attrs":{
            "color":"blue","carve":{"$id":1,"$depth":0}}}]}
    ]}]});
    assert_eq!(
        source(&recolored, &options),
        "[a]{.text-style color=red}[b]{.text-style color=blue}\n"
    );
}
