use carve::api::{Carve, WriteOptions, decode_tree};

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
    (w.source, losses)
}

// carve-rs#5529: the reported-opener candidate escapes the openers of both the bare and the failed bulk parse
// (C2-W-088); the bare backtick the bulk candidate left in the second link is one of them, and that candidate fails.
// The kind rescue then escapes every backtick run and reads back (carve#7872, carve#7876), as carve-js writes it.
#[test]
fn reported_opener_candidate_takes_the_opener_the_bulk_parse_reported() {
    let (output, losses) = write(
        r#"[{"type":"link","href":"","children":[{"type":"text","value":"`a"}]},{"type":"link","href":"","children":[{"type":"text","value":"``a"}]},{"type":"text","value":"a`"}]"#,
    );
    assert_eq!(output, "[\\`a]()[\\`\\`a]()a\\`\n");
    assert!(losses.is_empty(), "{losses:?}");
}
