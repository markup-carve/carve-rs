//! The public render-view call is a transient tree, not an interchange tree.

use carve::api::{self, Carve, ParseOptions, RenderOptions};
use serde_json::{Value, json};

#[test]
fn render_view_call_and_supplied_tree_agree() {
    let source = "{$v}: X\n\n{{ $v }}\n";
    let options = RenderOptions::default();
    let parsed = api::parse(source, &options.parse_options()).unwrap();
    let from_source = api::render_view(source, &options).unwrap();
    let from_tree = Carve::new().render_view_tree(&parsed, &options).unwrap();
    assert_eq!(from_source, from_tree);
    assert_eq!(from_source.origins().len(), 1);
    let node = *from_source.origins().keys().next().unwrap();
    assert_eq!(
        from_source
            .origin(api::RenderNodeIndex::new(node.0))
            .map(|origin| origin.name.as_str()),
        Some("v")
    );
    let from_source = serde_json::to_value(&from_source).unwrap();
    assert_eq!(from_source["children"][1]["type"], "paragraph");
    assert_eq!(from_source["children"][1]["pos"]["startLine"], 3);
    assert_eq!(from_source["children"][1]["origin"]["use"]["startLine"], 3);
    assert!(
        from_source["children"][1]["children"][0]
            .get("origin")
            .is_none()
    );
    assert!(api::decode_tree(&from_source.to_string(), &api::TreeReadOptions::default()).is_err());
    assert!(api::encode_tree(&parsed).contains("snippet_use"));
}

#[test]
fn json_boundary_returns_a_render_view() {
    let request = json!({"call":"renderView","source":"{$v}: X\n\n{{ $v }}\n"});
    let reply: Value = serde_json::from_str(&api::json::call(&request.to_string())).unwrap();
    assert_eq!(reply["ok"]["tree"]["children"][1]["origin"]["name"], "v");
    assert_eq!(reply["ok"]["tree"]["children"][1]["pos"]["startLine"], 3);
}

#[test]
fn supplied_tree_without_positions_keeps_null_origin_use() {
    let options = RenderOptions::default();
    let parsed = api::parse("{$v}: X\n\n{{ $v }}\n", &options.parse_options()).unwrap();
    let mut encode_options = api::EncodeOptions::default();
    encode_options.positions = false;
    let stripped = api::encode_tree_with(&parsed, encode_options);
    let tree = api::decode_tree(&stripped, &api::TreeReadOptions::default()).unwrap();
    let before = api::encode_tree(&tree);
    let view =
        serde_json::to_value(Carve::new().render_view_tree(&tree, &options).unwrap()).unwrap();
    assert_eq!(view["children"][1]["origin"]["use"], Value::Null);
    assert_eq!(api::encode_tree(&tree), before);
}

#[test]
fn roundtrip_carriers_do_not_enter_the_render_view() {
    let source = "{$v}: X\n\nA {{ $v }} B.\n";
    let default = api::render_view(source, &RenderOptions::default()).unwrap();
    let mut roundtrip = RenderOptions::default();
    roundtrip.roundtrip = true;
    assert_eq!(api::render_view(source, &roundtrip).unwrap(), default);
}

#[test]
fn caption_slot_keeps_its_inline_copy_origin() {
    let source = "{$v}: X\n\n![a](a.png)\n^ {{ $v }}\n";
    let view =
        serde_json::to_value(api::render_view(source, &RenderOptions::default()).unwrap()).unwrap();
    assert_eq!(
        view["children"][1]["caption"]["children"][0]["children"][0]["origin"]["name"],
        "v"
    );
}

#[test]
fn extension_slots_expand_with_their_fallback() {
    let source = "{$v}: X\n\n:::: tabs\n::: tab \"A\"\n{{ $v }}\n:::\n::::\n";
    let request = json!({
        "call": "renderView",
        "source": source,
        "options": { "extensions": ["carve.tabs"] }
    });
    let reply: Value = serde_json::from_str(&api::json::call(&request.to_string())).unwrap();
    let tab = &reply["ok"]["tree"]["children"][1]["slots"]["tabs"][0];
    assert_eq!(tab["fallback"][1]["origin"]["name"], "v");
    assert_eq!(tab["slots"]["body"][0]["origin"]["name"], "v");
}

#[test]
fn supplied_extension_slot_expands_without_a_fallback_copy() {
    let source = "{$v}: X\n\n:::: tabs\n::: tab \"A\"\n{{ $v }}\n:::\n::::\n";
    let options = json!({ "extensions": ["carve.tabs"] });
    let parse = json!({ "call": "parse", "source": source, "options": options });
    let parsed: Value = serde_json::from_str(&api::json::call(&parse.to_string())).unwrap();
    let mut tree = parsed["ok"]["tree"].clone();
    tree["children"][1]["fallback"] = json!([]);
    tree["children"][1]["slots"]["tabs"][0]["fallback"] = json!([]);
    let request = json!({ "call": "renderView", "tree": tree, "options": options });
    let reply: Value = serde_json::from_str(&api::json::call(&request.to_string())).unwrap();
    let body = &reply["ok"]["tree"]["children"][1]["slots"]["tabs"][0]["slots"]["body"];
    assert_eq!(body[0]["type"], "paragraph");
    assert_eq!(body[0]["origin"]["name"], "v");
}

#[test]
fn supplied_metadata_title_expands_its_inline_use() {
    let source = "{$v}: X\n\nA\n";
    let parsed = api::parse(source, &ParseOptions::default()).unwrap();
    let mut tree: Value = serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
    tree["children"][1]["metadata"] = json!({
        "title": [{ "type": "snippet_use", "name": "v", "mode": "inline" }]
    });
    let request = json!({ "call": "renderView", "tree": tree });
    let reply: Value = serde_json::from_str(&api::json::call(&request.to_string())).unwrap();
    let title = &reply["ok"]["tree"]["children"][1]["metadata"]["title"][0];
    assert_eq!(title["type"], "text");
    assert_eq!(title["value"], "X");
    assert_eq!(title["origin"]["name"], "v");
    assert!(title["origin"]["use"].is_null());
}

#[test]
fn supplied_document_metadata_expands_in_the_render_view() {
    let parsed = api::parse("{$v}: X\n\nA\n", &ParseOptions::default()).unwrap();
    let mut tree: Value = serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
    tree["metadata"] = json!({
        "title": [{ "type": "snippet_use", "name": "v", "mode": "inline" }],
        "abstract": [{ "type": "paragraph", "children": [
            { "type": "snippet_use", "name": "v", "mode": "inline" }
        ] }]
    });
    let request = json!({ "call": "renderView", "tree": tree });
    let reply: Value = serde_json::from_str(&api::json::call(&request.to_string())).unwrap();
    let metadata = &reply["ok"]["tree"]["metadata"];
    assert_eq!(metadata["title"][0]["value"], "X");
    assert_eq!(metadata["title"][0]["origin"]["name"], "v");
    assert_eq!(metadata["abstract"][0]["children"][0]["value"], "X");
    assert_eq!(
        metadata["abstract"][0]["children"][0]["origin"]["name"],
        "v"
    );
}

#[test]
fn document_metadata_uses_follow_declared_slot_order_at_the_budget() {
    let parsed = api::parse("{$v}: X\n\nA\n", &ParseOptions::default()).unwrap();
    let mut tree: Value = serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
    tree["metadata"] = json!({
        "subtitle": [{ "type": "snippet_use", "name": "v", "mode": "inline" }],
        "title": [{ "type": "snippet_use", "name": "v", "mode": "inline" }]
    });
    let supplied = api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default()).unwrap();
    let view = carve::snippet::with_limits(
        carve::snippet::Limits {
            nodes: Some(1),
            ..Default::default()
        },
        || {
            Carve::new()
                .render_view_tree(&supplied, &RenderOptions::default())
                .unwrap()
        },
    );
    let view = serde_json::to_value(view).unwrap();
    assert_eq!(view["metadata"]["title"][0]["value"], "X");
    assert_eq!(view["metadata"]["subtitle"][0]["value"], "{{ $v }}");
    assert!(view["metadata"]["subtitle"][0].get("origin").is_none());
}

#[test]
fn include_caption_and_metadata_expand_in_the_render_view() {
    let source = "{$v}: X\n\n{{ a.txt @code }}\n^ {{ $v }}\n";
    let parsed = api::parse(source, &ParseOptions::default()).unwrap();
    let mut tree: Value = serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
    tree["children"][1]["metadata"] = json!({
        "title": [{ "type": "snippet_use", "name": "v", "mode": "inline" }]
    });
    let request = json!({ "call": "renderView", "tree": tree });
    let reply: Value = serde_json::from_str(&api::json::call(&request.to_string())).unwrap();
    let include = &reply["ok"]["tree"]["children"][1];
    assert_eq!(
        include["caption"]["children"][0]["children"][0]["value"],
        "X"
    );
    assert_eq!(
        include["caption"]["children"][0]["children"][0]["origin"]["name"],
        "v"
    );
    assert_eq!(include["metadata"]["title"][0]["value"], "X");
    assert_eq!(include["metadata"]["title"][0]["origin"]["name"], "v");
}
