use carve::api::{self, Carve, EncodeOptions, ParseOptions, WriteOptions};
use serde_json::json;

#[test]
fn superscript_content_brace_openers_keep_their_minimal_escapes() {
    let source = "{^a \\{^ b^} {^a \\{^ b^}\n";
    let written = Carve::new()
        .format(source, &carve::api::FormatOptions::default())
        .unwrap();
    assert_eq!(written, source);
}

#[test]
fn superscript_with_escaped_carets_and_braces_round_trips() {
    let source = "{^\\^\\{\\^\\\\{\\^\\{x^}\n";
    let carve = Carve::new();
    let written = carve
        .format_with_diagnostics(source, &carve::api::FormatOptions::default())
        .unwrap();
    assert!(written.diagnostics.is_empty(), "{:?}", written.diagnostics);
    let tree = |source: &str| {
        let encoded =
            api::encode_tree_with(&carve.parse(source, &ParseOptions::default()).unwrap(), {
                let mut value = EncodeOptions::default();
                value.positions = false;
                value
            });
        let mut value: serde_json::Value = serde_json::from_str(&encoded).unwrap();
        value.as_object_mut().unwrap().remove("srcByteLength");
        value
    };
    assert_eq!(tree(&written.source), tree(source));
    assert_eq!(
        carve
            .format(&written.source, &carve::api::FormatOptions::default())
            .unwrap(),
        written.source
    );
}

#[test]
fn glued_span_loss_names_the_missing_child() {
    let input = json!({"type":"document","astVersion":"3.0","children":[{"type":"line_block","children":[{"type":"line","children":[{"type":"emphasis","children":[{"type":"math","display":false,"value":"."},{"type":"code","value":"c"}]}]}]}]});
    let tree = api::decode_tree(&input.to_string(), &api::TreeReadOptions::default()).unwrap();
    let written = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    let losses: Vec<_> = written
        .diagnostics
        .iter()
        .map(|e| (e.code.as_str(), e.path.as_deref()))
        .collect();
    assert_eq!(
        losses,
        [
            (
                "field-unspellable",
                Some("/children/0/children/0/children/0/children/0/value")
            ),
            (
                "structure-unspellable",
                Some("/children/0/children/0/children/0/children/1")
            )
        ]
    );
}

#[test]
fn glued_span_loss_in_a_paragraph_names_the_missing_child() {
    let input = json!({"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"emphasis","children":[{"type":"math","display":false,"value":"."},{"type":"code","value":"c"}]}]}]});
    let tree = api::decode_tree(&input.to_string(), &api::TreeReadOptions::default()).unwrap();
    let written = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    let losses: Vec<_> = written
        .diagnostics
        .iter()
        .map(|e| (e.code.as_str(), e.path.as_deref()))
        .collect();
    assert_eq!(
        losses,
        [
            (
                "field-unspellable",
                Some("/children/0/children/0/children/0/value")
            ),
            (
                "structure-unspellable",
                Some("/children/0/children/0/children/1")
            ),
        ]
    );
}
