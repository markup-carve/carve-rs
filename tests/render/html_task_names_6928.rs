//! C2-H-174: a task with no direct text reads descendant slots before the fallback.

use carve::api;
use carve::options::RenderOptions;
use serde_json::json;

#[test]
fn code_titles_and_direct_paragraph_captions_name_the_task() {
    for (source, label) in [
        ("- [ ] ```js \"Title\"\n  code\n  ```", "Title"),
        ("- [ ] ![](img.png)\n  ^ A caption", "A caption"),
        ("- [ ] ::: note \"Titled\"\n  :::", "Titled"),
    ] {
        let html = api::render(source, &RenderOptions::default()).expect("render");
        assert!(
            html.contains(&format!("aria-label=\"{label}\"")),
            "{source}: {html}"
        );
    }
}

#[test]
fn declared_extension_body_names_a_textless_task() {
    let tree = json!({
        "type": "document", "astVersion": "3.0",
        "extensions": [{"name": "ex.box", "version": "1", "required": false, "slots": ["body"]}],
        "children": [{
            "type": "list", "marker": {"kind": "bullet", "char": "-"}, "spacing": "tight",
            "children": [{
                "type": "list_item", "task": {"mark": " "},
                "children": [{
                    "type": "block_extension", "name": "ex.box", "version": "1",
                    "children": [], "fallback": [],
                    "slots": {"body": [{"type": "paragraph", "children": [
                        {"type": "text", "value": "In slot"}
                    ]}]}
                }]
            }]
        }]
    });
    let tree =
        api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default()).expect("valid tree");
    let arena = carve::Arena::new();
    let html = carve::html::render(&tree.document().in_arena(&arena), &RenderOptions::default());
    assert!(html.contains("aria-label=\"In slot\""), "{html}");
}

#[test]
fn an_empty_localized_fallback_still_names_the_task() {
    let mut options = RenderOptions::default();
    options.labels.task = String::new();
    let html = api::render("- [x] %% hidden", &options).expect("render");
    assert!(html.contains("aria-label=\"Task\""), "{html}");
}
