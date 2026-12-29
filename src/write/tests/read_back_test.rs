//! A source with a loss is parsed once for the texts, the links and the names of its tree.
use super::{ReadBack, Settings, finish_losses, with_kept_links, write_value};
use crate::view::V;
use serde_json::{Value, json};

/// The source of a paragraph of `inlines`, and how often the step for the texts and the one for the links parse one.
fn finished(inlines: &Value) -> (String, [usize; 2]) {
    let doc = json!({"type": "document", "astVersion": "3.0",
        "children": [{"type": "paragraph", "children": inlines}]});
    let settings = Settings::default();
    let first = write_value(&doc, &settings);
    assert!(!first.1.is_empty(), "the write has a loss: {inlines}");
    let view = V::Json(&doc);
    let arena = std::cell::OnceCell::new();
    let read_back = ReadBack::new(&arena);
    let parses = || crate::PREPARE_COUNT.with(|count| count.replace(0));
    parses();
    let texts = finish_losses(view, &settings, first, &read_back, |_| None);
    let for_texts = parses();
    let (source, _) = with_kept_links(view, texts, &read_back, |_| None);
    (source, [for_texts, parses()])
}

#[test]
fn an_unchanged_source_is_parsed_once() {
    let bob = json!({"type": "mention", "kind": "user", "target": "bob"});
    let text = |value: &str| json!({"type": "text", "value": value});
    let link = json!({"type": "link", "href": "u", "children": [text("c")]});
    let empty = json!({"type": "strong", "attrs": {"classes": ["x"]}, "children": []});
    assert_eq!(
        finished(&json!([text("a"), bob])),
        ("a@bob\n".into(), [1, 0])
    );
    let (_, count) = finished(&json!([text("a\n\nb"), link]));
    assert_eq!(count, [1, 0]);
    let (_, count) = finished(&json!([text("a"), empty]));
    assert_eq!(count, [1, 0]);
}

#[test]
fn another_source_is_parsed_again() {
    let doc = json!({"type": "document", "astVersion": "3.0", "children": [{"type": "paragraph", "children": [
        {"type": "text", "value": "a"}, {"type": "mention", "kind": "user", "target": "bob"}]}]});
    let first = write_value(&doc, &Settings::default());
    let finish = |held: Option<&str>| {
        let arena = std::cell::OnceCell::new();
        let read_back = ReadBack::new(&arena);
        assert!(held.is_none_or(|held| read_back.of(held).is_some()));
        crate::PREPARE_COUNT.with(|count| count.set(0));
        let written = with_kept_links(V::Json(&doc), first.clone(), &read_back, |_| None);
        let count = crate::PREPARE_COUNT.with(std::cell::Cell::get);
        (format!("{written:?}"), count)
    };
    let (written, count) = finish(None);
    assert_eq!(count, 1);
    assert_eq!(finish(Some(&first.0)), (written.clone(), 0));
    assert_eq!(finish(Some("a @bob\n")), (written, 1));
}
