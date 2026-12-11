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

// carve-rs#5674 (C2-B-236): the value is the rest of the line after the marker's one space, blanks included, so a
// text that starts with blanks reads back from its own source.
#[test]
fn definition_value_keeps_its_leading_blanks() {
    let read = Carve::new()
        .parse("{$v}:   a\n", &carve::api::ParseOptions::default())
        .unwrap();
    let json = carve::api::encode_tree(&read);
    assert!(json.contains(r#""value":"  a""#), "{json}");
    let cases = [
        (r#"[{"type":"text","value":"  a"}]"#, "{$v}:   a\n"),
        (
            r#"[{"type":"text","value":"  a [d]{e}"}]"#,
            "{$v}:   a \\[d]{e}\n",
        ),
        (
            r#"[{"type":"text","value":" x [ddd]{e}"}]"#,
            "{$v}:  x \\[ddd]{e}\n",
        ),
    ];
    for (inlines, expected) in cases {
        let (output, losses) = write(inlines);
        assert_eq!(output, expected, "{inlines}");
        assert!(losses.is_empty(), "{inlines}: {losses:?}");
    }
}
