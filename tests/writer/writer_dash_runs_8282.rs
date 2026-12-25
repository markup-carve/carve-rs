use carve::api::{self, Carve, ParseOptions, TreeReadOptions, WriteOptions};

#[test]
fn supplied_trees_keep_hyphens_between_dash_runs() {
    let host = Carve::new();
    for line in [
        r"x --------------\----",
        r"x --------------\---- ----\--->",
        r"> - x --------------\----",
    ] {
        let input = format!("{line}\n");
        let parsed = api::parse(&input, &ParseOptions::default()).expect("parse source");
        let tree = api::decode_tree(&api::encode_tree(&parsed), &TreeReadOptions::default())
            .expect("decode supplied tree");
        let result = host
            .write_with_diagnostics(&tree, &WriteOptions::default())
            .expect("write supplied tree");
        assert!(
            result.diagnostics.is_empty(),
            "{line}: {:?}",
            result.diagnostics
        );
        assert_eq!(result.source, input);
    }
}
