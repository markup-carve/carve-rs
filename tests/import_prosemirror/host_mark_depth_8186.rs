//! Mark depths mixed with host marks without depth (carve#8186).

use carve::api::prosemirror::{
    Mapping, ProseMirrorInput, ProseMirrorOptions, from_prosemirror, to_prosemirror,
};
use carve::api::{Carve, ParseOptions, WriteOptions};
use serde_json::{Value, json};

fn save_source(doc: &Value, options: &ProseMirrorOptions) -> String {
    let carve = Carve::new();
    let tree = from_prosemirror(&carve, ProseMirrorInput::Value(doc), options)
        .expect("import")
        .tree;
    carve.write(&tree, &WriteOptions::default()).expect("write")
}

fn reload(source: &str, options: &ProseMirrorOptions) -> Value {
    let tree = carve::api::parse(source, &ParseOptions::default()).expect("parse");
    let doc = to_prosemirror(&tree, options).expect("render");
    serde_json::to_value(doc.doc).expect("editor JSON")
}

#[test]
fn a_host_mark_without_depth_stays_outside_after_loading() {
    let mapping = Mapping::from_json(&json!({
        "marks": {"textStyle": {"as": "span", "class": "text-style", "attributes": ["color"]}}
    }))
    .expect("mapping");
    let mut options = ProseMirrorOptions::default();
    options.mapping = mapping;
    let source = "note [*marked*]{.text-style color=#c00} end\n";
    let loaded = reload(source, &options);
    assert_eq!(save_source(&loaded, &options), source);
    let mixed = json!({"type": "doc", "content": [{"type": "paragraph", "content": [{
        "type": "text", "text": "x", "marks": [
            {"type": "link", "attrs": {"href": "https://example.com", "carve": {"$depth": 2}}},
            {"type": "textStyle", "attrs": {"color": "#c00"}},
            {"type": "bold", "attrs": {"carve": {"$depth": 0}}}
        ]
    }]}]});
    assert_eq!(
        save_source(&mixed, &options),
        "*[[x]{.text-style color=#c00}](https://example.com)*\n"
    );
    let kit_outside = json!({"type": "doc", "content": [{"type": "paragraph", "content": [{
        "type": "text", "text": "x", "marks": [
            {"type": "textStyle", "attrs": {"color": "#c00"}},
            {"type": "bold", "attrs": {"carve": {"$depth": 0}}}
        ]
    }]}]});
    assert_eq!(
        save_source(&kit_outside, &options),
        "*[x]{.text-style color=#c00}*\n"
    );
    let deleted_outer = json!({"type": "doc", "content": [{"type": "paragraph", "content": [{
        "type": "text", "text": "x", "marks": [
            {"type": "bold", "attrs": {"carve": {"$depth": 1}}},
            {"type": "textStyle", "attrs": {"color": "#c00"}}
        ]
    }]}]});
    assert_eq!(
        save_source(&deleted_outer, &options),
        "*[x]{.text-style color=#c00}*\n"
    );
    let normalized_three = json!({"type": "doc", "content": [{"type": "paragraph", "content": [{
        "type": "text", "text": "x", "marks": [
            {"type": "italic", "attrs": {"carve": {"$depth": 1}}},
            {"type": "textStyle", "attrs": {"color": "#c00"}},
            {"type": "bold", "attrs": {"carve": {"$depth": 0}}}
        ]
    }]}]});
    assert_eq!(
        save_source(&normalized_three, &options),
        "*/[x]{.text-style color=#c00}/*\n"
    );
    let no_depth_gap = json!({"type": "doc", "content": [{"type": "paragraph", "content": [{
        "type": "text", "text": "x", "marks": [
            {"type": "bold", "attrs": {"carve": {"$depth": 0}}},
            {"type": "textStyle", "attrs": {"color": "#c00"}},
            {"type": "italic", "attrs": {"carve": {"$depth": 1}}}
        ]
    }]}]});
    assert_eq!(
        save_source(&no_depth_gap, &options),
        "*/[x]{.text-style color=#c00}/*\n"
    );
    for variant in 0..1000 {
        let marks = if variant % 2 == 0 {
            json!([{"type": "textStyle", "attrs": {"color": "#c00"}}, {"type": "bold"}])
        } else {
            json!([{"type": "bold"}, {"type": "textStyle", "attrs": {"color": "#c00"}}])
        };
        let doc = json!({"type": "doc", "content": [{"type": "paragraph", "content": [
            {"type": "text", "text": format!("before{variant} ")},
            {"type": "text", "text": format!("mark{variant}"), "marks": marks},
            {"type": "text", "text": format!(" after{variant}")}
        ]}]});
        let first = save_source(&doc, &options);
        let loaded = reload(&first, &options);
        assert_eq!(save_source(&loaded, &options), first);
    }
}
