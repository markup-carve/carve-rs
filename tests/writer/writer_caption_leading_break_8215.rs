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
    write_value(&input)
}

fn write_value(input: &Value) -> (String, usize) {
    let document = api::decode_tree(&input.to_string(), &TreeReadOptions::default())
        .expect("valid caption test tree");
    let output = Carve::default()
        .write_with_diagnostics(&document, &WriteOptions::default())
        .expect("valid caption test tree");
    (output.source, output.diagnostics.len())
}

fn host_tree(source: &str) -> Value {
    let mut parse_options = ParseOptions::default();
    parse_options.positions = false;
    let parsed = api::parse(source, &parse_options).expect("valid caption host");
    let mut encode_options = EncodeOptions::default();
    encode_options.positions = false;
    serde_json::from_str(&api::encode_tree_with(&parsed, encode_options)).expect("valid host tree")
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
    const HOSTS: [&str; 4] = ["> x", "![x](i)", "```\nx\n```", "|= x |\n| y |"];
    const STARTS: [&str; 10] = [
        "*a* b", "# x", "/a/ b", "[x](y)", "`x`", "^ x", "- x", "a *b*", "a # b", "a\\b",
    ];
    for i in 0..1000 {
        let value = format!("{} {}", STARTS[i % STARTS.len()], "x".repeat(i / 40 + 1));
        let text = json!({"type":"text","value":value});
        let mut baseline = host_tree(HOSTS[i % HOSTS.len()]);
        baseline["children"][0]["caption"] =
            json!({"type":"caption","children":[{"type":"paragraph","children":[text.clone()]}]});
        let (plain, plain_losses) = write_value(&baseline);
        let mut broken_tree = baseline.clone();
        broken_tree["children"][0]["caption"]["children"][0]["children"] =
            json!([{"type":"soft_break"}, text]);
        let (broken, losses) = write_value(&broken_tree);
        assert_eq!(plain_losses, 0, "baseline variant {i}");
        assert_eq!(broken, plain, "variant {i}");
        assert_eq!(losses, 1, "variant {i}");
        let actual = host_tree(&plain);
        assert_eq!(
            actual["children"], baseline["children"],
            "round trip variant {i}"
        );
    }
}
