use carve::api::{Carve, WriteOptions, decode_tree};

fn write(inlines: &str) -> (String, Vec<String>) {
    let tree = decode_tree(&format!(
        r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"snippet_definition","name":"v","children":{inlines}}}]}}"#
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
    (w.source, losses)
}

// carve#7847 (C2-W-159, C2-W-088): the text of a snippet definition is inline content, so a construct it would read
// as takes the escape it takes in a paragraph, with no loss.
#[test]
fn definition_text_takes_the_paragraph_escape() {
    let cases = [
        (
            r#"[{"type":"text","value":"a [d]{e}"}]"#,
            "{$v}: a \\[d]{e}\n",
        ),
        (r#"[{"type":"text","value":"[d]{e}"}]"#, "{$v}: \\[d]{e}\n"),
        (
            r#"[{"type":"text","value":"a [d](u)"}]"#,
            "{$v}: a \\[d](u)\n",
        ),
        (r#"[{"type":"text","value":"a ^[d]"}]"#, "{$v}: a ^\\[d]\n"),
        (r#"[{"type":"text","value":"a [^d]"}]"#, "{$v}: a \\[^d]\n"),
        (
            r#"[{"type":"text","value":"a [d]{.c}"}]"#,
            "{$v}: a \\[d]{.c}\n",
        ),
        (
            r#"[{"type":"text","value":"a *b* x"}]"#,
            "{$v}: a \\*b* x\n",
        ),
        (r#"[{"type":"text","value":"a [d] x"}]"#, "{$v}: a [d] x\n"),
        (
            r#"[{"type":"code","value":"k"},{"type":"text","value":"[d]{e}"}]"#,
            "{$v}: `k`\\[d]{e}\n",
        ),
    ];
    for (inlines, expected) in cases {
        let (output, losses) = write(inlines);
        assert_eq!(output, expected, "{inlines}");
        assert!(losses.is_empty(), "{inlines}: {losses:?}");
    }
}
