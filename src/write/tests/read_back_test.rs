//! A source with a loss is parsed once for the texts, the links and the names of its tree.
use super::{ReadBack, Settings, finish_losses, with_kept_links, write_value};
use crate::view::V;
use serde_json::{Value, json};

/// The source of a paragraph of `inlines`, and how often the steps behind the write parse one.
fn finished(inlines: &Value) -> (String, usize) {
    let doc = json!({"type": "document", "astVersion": "3.0",
        "children": [{"type": "paragraph", "children": inlines}]});
    let settings = Settings::default();
    let first = write_value(&doc, &settings);
    assert!(!first.1.is_empty(), "the write has a loss: {inlines}");
    let view = V::Json(&doc);
    let arena = crate::Arena::for_input(&first.0);
    let read_back = ReadBack::new(&arena);
    crate::PREPARE_COUNT.with(|count| count.set(0));
    let texts = finish_losses(view, &settings, first, &read_back, |_| None);
    let (source, _) = with_kept_links(view, texts, &read_back, |_| None);
    (source, crate::PREPARE_COUNT.with(std::cell::Cell::get))
}

#[test]
fn an_unchanged_source_is_parsed_once() {
    let bob = json!({"type": "mention", "kind": "user", "target": "bob"});
    let text = |value: &str| json!({"type": "text", "value": value});
    let link = json!({"type": "link", "href": "u", "children": [text("c")]});
    let empty = json!({"type": "strong", "attrs": {"classes": ["x"]}, "children": []});
    assert_eq!(finished(&json!([text("a"), bob])), ("a@bob\n".into(), 1));
    let (_, count) = finished(&json!([text("a\n\nb"), link]));
    assert_eq!(count, 1);
    let (_, count) = finished(&json!([text("a"), empty]));
    assert_eq!(count, 1);
}

#[test]
fn a_source_with_a_new_backslash_is_parsed_again() {
    let text = |value: &str| json!({"type": "text", "value": value});
    let name = json!({"type": "mention", "kind": "user", "target": "bob"});
    let empty = json!({"type": "strong", "attrs": {"classes": ["x"]}, "children": []});
    let inlines = json!([text("a"), name, text(" *b"), empty, text("c*")]);
    let (source, count) = finished(&inlines);
    assert!(source.contains('\\'), "{source}");
    assert!(count > 1, "{count}");
}
