//! C2-W-059, C2-W-067: hard breaks added to a cell keep the recorded rows that end its line comments (carve#8759).
use crate::tree_losses::{FIELD, NODE, block, comment, hard, soft, text};
use carve::api::{
    Carve, FormatOptions, ParseOptions, TreeReadOptions, WriteOptions, decode_tree, encode_tree,
    parse_with_layout,
};
use serde_json::{Value, json};

const CELL: &str = "/children/0/children/0/children/0/children/0/children/0";

/// The first cell of `source` with `added` at its end, written with the layout of `source`.
fn edited(source: &str, added: &[Value]) -> (String, Vec<(String, String)>) {
    let parsed = parse_with_layout(source, &ParseOptions::default()).unwrap();
    let mut tree: Value = serde_json::from_str(&encode_tree(&parsed.tree)).unwrap();
    let content = tree.pointer_mut(&format!("{CELL}/children")).unwrap();
    content.as_array_mut().unwrap().extend_from_slice(added);
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default()).unwrap();
    let mut options = WriteOptions::default();
    options.layout = Some(parsed.layout);
    let written = Carve::new()
        .write_with_diagnostics(&tree, &options)
        .unwrap();
    let losses = written.diagnostics.iter().map(|loss| {
        let path = loss.path.clone().unwrap_or_default();
        let below = path.replace(&format!("{CELL}/children/"), "");
        (loss.code.to_string(), below)
    });
    (written.source, losses.collect())
}

#[test]
fn an_added_break_keeps_the_recorded_rows() {
    let (a, b, c) = (text("a"), text("b"), text("c"));
    let caps = |children: Value| block("small_caps", &children);
    let one = "| %% x |\n+ a |\n";
    let two = "| %% x |\n+ a\\ |\n+ b |\n";
    for (source, added, expected, losses) in [
        (
            one,
            vec![hard(), b.clone()],
            "| %% x |\n+ a\\ |\n+ b |\n",
            vec![],
        ),
        (
            two,
            vec![hard(), c.clone()],
            "| %% x |\n+ a\\ |\n+ b\\ |\n+ c |\n",
            vec![],
        ),
        (
            two,
            vec![hard(), c.clone(), hard(), b.clone()],
            "| %% x |\n+ a\\ |\n+ b\\ |\n+ c\\ |\n+ b |\n",
            vec![],
        ),
        (two, vec![hard()], "| %% x |\n+ a\\ |\n+ b\\  |\n", vec![]),
        (
            "| %% x |\n+ a\\ |\n+ b |\n+ c |\n",
            vec![hard(), a.clone()],
            "| %% x |\n+ a\\ |\n+ b |\n+ c\\ |\n+ a |\n",
            vec![],
        ),
        (
            two,
            vec![caps(json!([hard(), c]))],
            "| %% x |\n+ a\\ |\n+ b\\ |\n+ c |\n",
            vec![(NODE, "4")],
        ),
        (
            two,
            vec![caps(json!([hard()]))],
            "| %% x |\n+ a\\ |\n+ b\\  |\n",
            vec![(NODE, "4")],
        ),
        (
            "| %% x\\ |\n+ a |\n",
            vec![hard(), b.clone()],
            "| %% x\\ |\n+ a\\ |\n+ b |\n",
            vec![],
        ),
        (
            "| %% x |\n+ a\\ |\n+ b %% y\\ |\n",
            vec![hard(), c.clone()],
            "| %% x |\n+ a\\ |\n+ b %% y\\\\ |\n+ c |\n",
            vec![(FIELD, "4/value"), (NODE, "5")],
        ),
        (
            "| %% x | y |\n+ a\\ | |\n+ b | z |\n",
            vec![hard(), c.clone()],
            "| %% x | y |\n+ a\\ | |\n+ b\\ | z |\n+ c | |\n",
            vec![],
        ),
        (
            two,
            vec![comment("line", "y"), hard(), c],
            "| %% x |\n+ a\\ |\n+ b %% y\\ |\n+ c |\n",
            vec![(FIELD, "4/value"), (NODE, "5")],
        ),
        // A soft break has no row, so a mark around it stays in one.
        (
            one,
            vec![hard(), block("strong", &json!([a, soft(), b]))],
            "| %% x a\\ |\n+ *a b* |\n",
            vec![
                (FIELD, "0/value"),
                (FIELD, "1/value"),
                (NODE, "2"),
                (NODE, "3/children/1"),
            ],
        ),
    ] {
        let losses: Vec<_> = losses
            .iter()
            .map(|(code, at): &(&str, &str)| ((*code).to_string(), (*at).to_string()))
            .collect();
        let written = edited(source, &added);
        assert_eq!(written, (expected.to_string(), losses), "{source}{added:?}");
        let formatted = Carve::new().format(expected, &FormatOptions::default());
        assert_eq!(formatted.unwrap(), expected);
    }
}
