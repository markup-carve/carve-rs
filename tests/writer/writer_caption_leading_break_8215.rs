//! C2-B-146, C2-W-088, C2-W-117: a supplied caption keeps the content its line can hold.
use carve::api::{self, Carve, EncodeOptions, TreeReadOptions, WriteOptions};
use carve::options::ParseOptions;
use serde_json::{Value, json};

fn tree(children: Vec<Value>) -> Value {
    json!({
        "type": "document", "astVersion": "3.0", "children": [{
            "type": "block_quote", "children": [{"type":"paragraph","children":[{"type":"text","value":"x"}]}],
            "caption": {"type":"caption","children":[{"type":"paragraph","children":children}]}
        }]
    })
}

fn write(children: Vec<Value>) -> (String, usize) {
    let input = tree(children);
    let document = api::decode_tree(&input.to_string(), &TreeReadOptions::default())
        .expect("valid caption test tree");
    let output = Carve::default()
        .write_with_diagnostics(&document, &WriteOptions::default())
        .expect("valid caption test tree");
    (output.source, output.diagnostics.len())
}

#[test]
fn caption_leading_break_cases() {
    assert_eq!(
        write(vec![
            json!({"type":"soft_break"}),
            json!({"type":"text","value":"*a* b"})
        ]),
        ("> x\n^ \\*a* b\n".into(), 1)
    );
    assert_eq!(
        write(vec![
            json!({"type":"soft_break"}),
            json!({"type":"text","value":"# x"})
        ]),
        ("> x\n^ \\# x\n".into(), 1)
    );
    assert_eq!(
        write(vec![
            json!({"type":"hard_break"}),
            json!({"type":"text","value":"a"})
        ]),
        ("> x\n^ \\\n  a\n".into(), 0)
    );
    assert_eq!(
        write(vec![
            json!({"type":"hard_break"}),
            json!({"type":"soft_break"}),
            json!({"type":"text","value":"a"})
        ]),
        ("> x\n^ \\\n  a\n".into(), 1)
    );
}

#[test]
fn caption_text_variants_round_trip() {
    const STARTS: [&str; 10] = [
        "*a* b", "# x", "/a/ b", "[x](y)", "`x`", "^ x", "- x", "a *b*", "a # b", "a\\b",
    ];
    for i in 0..1000 {
        let value = format!("{} {}", STARTS[i % STARTS.len()], "x".repeat(i / 40 + 1));
        let text = json!({"type":"text","value":value});
        let (plain, plain_losses) = write(vec![text.clone()]);
        let (broken, losses) = write(vec![json!({"type":"soft_break"}), text.clone()]);
        assert_eq!(plain_losses, 0, "baseline variant {i}");
        assert_eq!(broken, plain, "variant {i}");
        assert_eq!(losses, 1, "variant {i}");
        let mut parse_options = ParseOptions::default();
        parse_options.positions = false;
        let parsed = api::parse(plain.as_str(), &parse_options).expect("valid caption test tree");
        let mut encode_options = EncodeOptions::default();
        encode_options.positions = false;
        let actual: Value = serde_json::from_str(&api::encode_tree_with(&parsed, encode_options))
            .expect("valid caption test tree");
        assert_eq!(actual, tree(vec![text]), "round trip variant {i}");
    }
}
