use carve::api::{Carve, FormatOptions, WriteOptions, decode_tree};

fn write(inlines: &str) -> (String, Vec<String>) {
    let tree = decode_tree(&format!(
        r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":{inlines}}}]}}"#
    ), &carve::api::TreeReadOptions::default())
    .unwrap();
    let w = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    let losses = w
        .diagnostics
        .iter()
        .map(|d| format!("{} {}", d.code, d.path.as_deref().unwrap_or("")))
        .collect();
    (w.output, losses)
}

// carve#7749: a code span the bulk candidate leaves wholly behind the link crosses none of its brackets, so the text
// that holds it is the node that does not read back (C2-W-124), not the link.
#[test]
fn code_span_behind_the_link_is_lost_at_its_text() {
    let (output, losses) = write(
        r#"[{"type":"link","href":"","children":[{"type":"text","value":"`a"}]},{"type":"text","value":"a``b`"}]"#,
    );
    assert_eq!(output, "[\\`a]()a`\\`b`\n");
    assert_eq!(losses, ["structure-unspellable /children/0/children/1"]);
    let source = "[\\`a]()a``b`\n";
    let formatted = Carve::new()
        .format(source, &FormatOptions::default())
        .unwrap();
    assert_eq!(formatted, source);
}
