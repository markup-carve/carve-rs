//! A ProseMirror document nested past the import depth limit is refused before the
//! bridge recurses, for JSON text and for a decoded value (carve-rs#5775).

// ProseMirror is a product name, not code.
#![allow(clippy::doc_markdown)]

use carve::api::prosemirror::{
    ProseMirrorError, ProseMirrorInput, ProseMirrorOptions, from_prosemirror,
    from_prosemirror_unchecked,
};
use carve::api::{Carve, Error, TreeErrorReason};

fn quotes(depth: usize) -> String {
    let open = r#"{"type":"blockquote","content":["#.repeat(depth);
    let close = "]}".repeat(depth);
    format!(
        r#"{{"type":"doc","content":[{open}{{"type":"paragraph","content":[{{"type":"text","text":"x"}}]}}{close}]}}"#
    )
}

fn too_deep<T>(result: &Result<T, ProseMirrorError>) -> bool {
    matches!(
        result,
        Err(ProseMirrorError::Carve(Error::Tree(e))) if e.reason == TreeErrorReason::TooDeep
    )
}

/// The stack of a process's main thread; the refusal must not need more.
const MAIN_STACK: usize = 8 * 1024 * 1024;

fn on_main_sized_stack<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(MAIN_STACK)
            .spawn_scoped(s, f)
            .expect("thread")
            .join()
            .expect("no panic")
    })
}

fn import_json(json: &str) -> Result<carve::api::prosemirror::ProseMirrorImport, ProseMirrorError> {
    from_prosemirror(
        &Carve::new(),
        ProseMirrorInput::Json(json),
        &ProseMirrorOptions::default(),
    )
}

#[test]
fn deep_json_text_is_refused_without_a_stack_overflow() {
    for depth in [614, 1_000, 20_000, 100_000] {
        let json = quotes(depth);
        assert!(
            on_main_sized_stack(|| too_deep(&import_json(&json))),
            "depth {depth}"
        );
        let unchecked = on_main_sized_stack(|| {
            from_prosemirror_unchecked(
                &Carve::new(),
                ProseMirrorInput::Json(&json),
                &ProseMirrorOptions::default(),
            )
        });
        assert!(too_deep(&unchecked), "unchecked, depth {depth}");
    }
}

#[test]
fn deep_value_is_refused_before_the_bridge_recurses() {
    let json = quotes(700);
    // Decoding and dropping the value recurse too: keep them off the test thread's small stack.
    let refused = on_main_sized_stack(|| {
        let mut de = serde_json::Deserializer::from_str(&json);
        de.disable_recursion_limit();
        let value: serde_json::Value = serde::Deserialize::deserialize(&mut de).expect("JSON");
        too_deep(&from_prosemirror(
            &Carve::new(),
            ProseMirrorInput::Value(&value),
            &ProseMirrorOptions::default(),
        ))
    });
    assert!(refused);
}

#[test]
fn deep_attributes_are_refused() {
    let attrs = format!("{}1{}", "[".repeat(100_000), "]".repeat(100_000));
    let json = format!(
        r#"{{"type":"doc","content":[{{"type":"paragraph","attrs":{{"x":{attrs}}},"content":[]}}]}}"#
    );
    assert!(on_main_sized_stack(|| too_deep(&import_json(&json))));
}

#[test]
fn nesting_at_the_bound_still_reaches_the_tree_reader() {
    // 616 nodes: the doc, the paragraph, the text and 613 quotes. The reader then refuses
    // the 613 block levels as before, with its own message.
    let result = on_main_sized_stack(|| import_json(&quotes(613)));
    let Err(ProseMirrorError::Carve(Error::Tree(e))) = result else {
        panic!("tree error expected");
    };
    assert_eq!(e.reason, TreeErrorReason::TooDeep);
    assert!(!e.message.contains("ProseMirror input"), "{}", e.message);
}

#[test]
fn shallow_quotes_still_convert() {
    let imported = import_json(&quotes(20)).expect("20 quotes convert");
    let source = Carve::new()
        .write(&imported.tree, &carve::api::WriteOptions::default())
        .expect("writes");
    assert!(source.trim_end().ends_with('x'), "{source}");
}

fn with_attribute(value: &str) -> String {
    format!(
        r#"{{"type":"doc","content":[{{"type":"paragraph","attrs":{{"x":{value}}},"content":[{{"type":"text","text":"a"}}]}}]}}"#
    )
}

#[test]
fn objects_in_attributes_do_not_count_as_nodes() {
    let mut value = "{}".to_string();
    for _ in 0..700 {
        value = format!(r#"{{"type":"arbitrary","x":{value}}}"#);
    }
    assert!(import_json(&with_attribute(&value)).is_ok());
}

#[test]
fn the_caller_stack_does_not_bound_the_accepted_depth() {
    // The test thread's 2 MB stack: decoding and the bridge run on their own stack.
    let arrays = format!("{}1{}", "[".repeat(2_400), "]".repeat(2_400));
    assert!(import_json(&with_attribute(&arrays)).is_ok());
    assert!(too_deep(&import_json(&quotes(613))));
}

#[test]
fn content_keys_in_attributes_do_not_count_as_nodes() {
    let mut value = "{}".to_string();
    for _ in 0..700 {
        value = format!(r#"{{"content":[{value}]}}"#);
    }
    assert!(import_json(&with_attribute(&value)).is_ok());
}
