use carve::api::{self, Carve, ParseOptions, WriteOptions};
use serde::Deserialize as _;
use serde_json::Value;
use std::fmt::Write as _;

fn same_write(input: &str) {
    let tree = api::parse(input, &ParseOptions::default()).unwrap();
    let copied =
        api::decode_tree(&api::encode_tree(&tree), &api::TreeReadOptions::default()).unwrap();
    let host = Carve::new();
    let options = WriteOptions::default();
    let typed = host.write_with_diagnostics(&tree, &options).unwrap();
    let wire = host.write_with_diagnostics(&copied, &options).unwrap();
    assert_eq!(typed, wire, "{input:?}");
}

#[test]
fn parsed_tree_and_wire_tree_write_identically() {
    let host = Carve::new();
    for source in ["- one\n  - two\n", "|= A |= B |\n| x | y |\n"] {
        let tree = api::parse(source, &ParseOptions::default()).unwrap();
        assert_eq!(host.write(&tree, &WriteOptions::default()).unwrap(), source);
    }
    for input in [
        "- one\n  - two\n",
        "|= A |= B |\n| x | y |\n",
        "# Head\n\n[Head][] and [link][l].\n\n[l]: /target\n",
        "A[^n] with *style*.\n\n[^n]: Note with [link](https://example.test).\n",
    ] {
        same_write(input);
    }
    let mut rows = String::new();
    for n in 0..64 {
        writeln!(&mut rows, "| item{n} | alpha beta gamma delta |").unwrap();
    }
    same_write(&format!("|= A |= B |\n{rows}"));
    for input in [
        include_str!("../../spec-conformance/examples.json"),
        include_str!(concat!(env!("OUT_DIR"), "/clause_cases.json")),
    ] {
        let mut reader = serde_json::Deserializer::from_str(input);
        reader.disable_recursion_limit();
        let value = Value::deserialize(&mut reader).unwrap();
        let cases = value
            .get("examples")
            .or_else(|| value.get("cases"))
            .and_then(Value::as_array)
            .unwrap();
        for case in cases.iter().take(100) {
            if let Some(input) = case.get("input").and_then(Value::as_str) {
                same_write(input);
            }
        }
    }
}
