use super::*;

fn lint_reads(source: &str) -> Result<(String, usize), crate::api::Error> {
    let before = LINT_READS.with(std::cell::Cell::get);
    let options = crate::api::FormatOptions::default();
    let out = crate::api::Carve::new().format(source, &options)?;
    Ok((out, LINT_READS.with(std::cell::Cell::get) - before))
}

#[test]
fn a_colon_at_the_end_of_a_text_needs_no_lint_walk() -> Result<(), crate::api::Error> {
    for source in ["For example:\n", "a *b*:\nc\n", "Use `x`: and `y`:\n"] {
        assert_eq!(lint_reads(source)?, (source.to_string(), 0));
    }
    Ok(())
}

/// The fence starts at the end of a text, and the next node follows it.
#[test]
fn a_fence_before_another_node_is_escaped() -> Result<(), crate::api::Error> {
    let tree = |value: &str| {
        let kids =
            serde_json::json!([{"type": "text", "value": value}, {"type": "code", "value": "c"}]);
        let paragraph = serde_json::json!({"type": "paragraph", "children": kids});
        serde_json::json!({"type": "document", "astVersion": "3.0", "children": [paragraph]})
    };
    for (value, out, reads) in [
        (":::", "\\:::`c`\n", 1),
        ("a:::", "a:::`c`\n", 1),
        ("::", "::`c`\n", 0),
    ] {
        let options = crate::api::TreeReadOptions::default();
        let tree = crate::api::decode_tree(&tree(value).to_string(), &options)?;
        let before = LINT_READS.with(std::cell::Cell::get);
        let written =
            crate::api::Carve::new().write(&tree, &crate::api::WriteOptions::default())?;
        assert_eq!(written, out);
        assert_eq!(
            LINT_READS.with(std::cell::Cell::get) - before,
            reads,
            "{value}"
        );
    }
    Ok(())
}
