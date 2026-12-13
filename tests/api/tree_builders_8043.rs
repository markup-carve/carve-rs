// carve#8043: the tree builders of C2-T-082 against the shared cases of C2-T-083.
use carve::api::{
    self, BulletListOptions, Carve, OrderedListOptions, ParseOptions, TableOptions, Tree,
    TreeReadOptions, WriteOptions, ast::Document, ast::ListSpacing, ast::Node,
};
use serde_json::Value;

const BUILDERS: [&str; 12] = [
    "text",
    "emphasis",
    "strong",
    "code",
    "link",
    "paragraph",
    "heading",
    "listItem",
    "bulletList",
    "orderedList",
    "table",
    "codeBlock",
];

fn shared_cases() -> Vec<Value> {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/spec-conformance/builders.json"
    ))
    .expect("builder cases");
    let file: Value = serde_json::from_str(&text).expect("json");
    file["cases"].as_array().expect("cases").clone()
}

fn string(value: &Value) -> String {
    value.as_str().expect("string").to_owned()
}

/// A child list of the fixture: strings stay strings, calls become nodes.
fn children(value: &Value) -> Vec<api::Child> {
    match value {
        Value::String(text) => vec![text.as_str().into()],
        Value::Array(items) => items
            .iter()
            .map(|item| match item {
                Value::String(text) => text.as_str().into(),
                call => build(call).into(),
            })
            .collect(),
        call => vec![build(call).into()],
    }
}

fn nodes(value: &Value) -> Vec<Node> {
    value.as_array().expect("list").iter().map(build).collect()
}

fn spacing(options: &Value) -> ListSpacing {
    match options["spacing"].as_str() {
        Some("loose") => ListSpacing::Loose,
        _ => ListSpacing::Tight,
    }
}

fn build(call: &Value) -> Node {
    let args = call["args"].as_array().expect("args");
    let options = args.get(1).cloned().unwrap_or(Value::Null);
    match call["builder"].as_str().expect("builder") {
        "text" => api::text(string(&args[0])),
        "emphasis" => api::emphasis(children(&args[0])),
        "strong" => api::strong(children(&args[0])),
        "code" => api::code(string(&args[0])),
        "link" => api::link(string(&args[0]), children(&args[1])),
        "paragraph" => api::paragraph(children(&args[0])),
        "heading" => api::heading(
            u8::try_from(args[0].as_u64().expect("level")).expect("level"),
            children(&args[1]),
        ),
        "listItem" => api::list_item(children(&args[0])),
        "bulletList" => api::bullet_list(
            nodes(&args[0]),
            BulletListOptions::default().spacing(spacing(&options)),
        ),
        "orderedList" => {
            let mut built = OrderedListOptions::default().spacing(spacing(&options));
            if let Some(start) = options["start"].as_i64() {
                built = built.start(start);
            }
            api::ordered_list(nodes(&args[0]), built)
        }
        "table" => {
            let rows: Vec<Vec<Vec<api::Child>>> = args[0]
                .as_array()
                .expect("rows")
                .iter()
                .map(|row| row.as_array().expect("row").iter().map(children).collect())
                .collect();
            api::table(
                rows,
                TableOptions::default().header(options["header"] == true),
            )
        }
        "codeBlock" => api::code_block(string(&args[0]), args.get(1).and_then(Value::as_str)),
        other => panic!("unknown builder {other}"),
    }
}

fn without_generated_ids(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.remove("generatedId");
            map.values_mut().for_each(without_generated_ids);
        }
        Value::Array(items) => items.iter_mut().for_each(without_generated_ids),
        _ => {}
    }
}

#[test]
fn c2_t_083_shared_cases() {
    let cases = shared_cases();
    assert_eq!(cases.len(), 29);
    for case in cases {
        let id = case["id"].as_str().expect("id");
        let mut document = Document::default();
        document.ast_version = "3.0".into();
        document.children = nodes(&case["blocks"]).into();
        let tree = Tree::try_from_document(&document, &TreeReadOptions::default())
            .unwrap_or_else(|e| panic!("{id}: {e}"));
        let encoded: Value = serde_json::from_str(&api::encode_tree(&tree)).expect("json");
        assert_eq!(
            encoded["children"], case["expected"]["children"],
            "{id}: children"
        );
        let written = Carve::default()
            .write_with_diagnostics(&tree, &WriteOptions::default())
            .unwrap_or_else(|e| panic!("{id}: {e}"));
        assert_eq!(
            written.source,
            case["expected"]["carve"].as_str().expect("carve"),
            "{id}"
        );
        assert!(
            written.diagnostics.is_empty(),
            "{id}: {:?}",
            written.diagnostics
        );
        let mut options = ParseOptions::default();
        options.positions = false;
        let parsed = api::parse(written.source.as_str(), &options).expect("parse");
        let mut parsed: Value = serde_json::from_str(&api::encode_tree(&parsed)).expect("json");
        without_generated_ids(&mut parsed);
        assert_eq!(
            parsed["children"], encoded["children"],
            "{id}: parse reads back the built document"
        );
    }
}

#[test]
fn shared_cases_use_every_builder() {
    let text = serde_json::to_string(&shared_cases()).expect("json");
    for name in BUILDERS {
        assert!(text.contains(&format!("\"builder\":\"{name}\"")), "{name}");
    }
}

#[test]
fn builders_take_strings_nodes_and_arrays() {
    let document = {
        let mut document = Document::default();
        document.ast_version = "3.0".into();
        document.children = vec![
            api::heading(2, ["A ", "b"]),
            api::paragraph([api::text("x "), api::strong("y")]),
            api::table([["a", "b"]], TableOptions::default()),
        ]
        .into();
        document
    };
    let tree = Tree::try_from_document(&document, &TreeReadOptions::default()).expect("valid");
    assert_eq!(
        Carve::default()
            .write(&tree, &WriteOptions::default())
            .expect("write"),
        "== A b\n\nx *y*\n\n| a | b |\n"
    );
}
