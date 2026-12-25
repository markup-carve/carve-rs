use carve::api::{self, Carve, ParseOptions, WriteOptions};
use serde::Deserialize as _;

#[test]
fn parsed_and_decoded_trees_write_identically_across_clause_inputs()
-> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn_scoped(scope, check_parity)?;
        worker
            .join()
            .map_err(|_| std::io::Error::other("writer parity worker panicked"))?
    })
}

fn check_parity() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let text = include_str!(concat!(env!("OUT_DIR"), "/clause_cases.json"));
    let mut reader = serde_json::Deserializer::from_str(text);
    reader.disable_recursion_limit();
    let cases = serde_json::Value::deserialize(&mut reader)?;
    let host = Carve::new();
    let mut checked = 0;
    let rows = cases["cases"]
        .as_array()
        .ok_or("conformance pack has no cases")?;
    for case in rows.iter().take(1_600) {
        let Some(input) = case["input"].as_str() else {
            continue;
        };
        let tree = api::parse(input, &ParseOptions::default())?;
        let decoded = api::decode_tree(&api::encode_tree(&tree), &api::TreeReadOptions::default())?;
        let options = WriteOptions::default();
        let direct = host.write_with_diagnostics(&tree, &options);
        let supplied = host.write_with_diagnostics(&decoded, &options);
        assert_eq!(direct, supplied, "clause case {}", case["id"]);
        checked += 1;
    }
    assert!(checked >= 1_000, "only {checked} cases had source input");
    Ok(())
}
