use carve::api::{self, Carve, ParseOptions, TreeReadOptions, WriteOptions};

#[test]
fn supplied_trees_keep_name_and_dash_boundaries() {
    let host = Carve::new();
    for line in [
        r"{_#t\-_}",
        r"{_#t\._}",
        r"{_#t.\-_}",
        r"{_@a.b-\._}",
        r"{_#t-\--_}",
        r"{/#tag --------\-/} q",
        r"x ---------\-a!",
        r"x --------\-a-------\-!",
        r"> {_word @user\-_}",
        r"| {_#tag\._} |",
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
