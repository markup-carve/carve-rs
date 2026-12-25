use crate::holds;

use carve::api::extension::ExtensionDeclaration;
use carve::api::{Error, TreeErrorReason, TreeReadOptions, decode_tree};
use carve::reader::{TreeError, read_tree_value};
use holds::{Gate, Holds};
use serde::Deserialize as _;
use serde_json::Value;

/// `(case id, cause)`.
const HELD: Holds = &[];

/// Reads `tree` with the declarations of the tabs extension registered.
fn read_with_tabs(tree: &Value) -> Result<(), TreeError> {
    let declare = |name: &str, slots: &[&str]| {
        let mut declaration = ExtensionDeclaration::new(name, "1");
        declaration.slots = slots.iter().map(ToString::to_string).collect();
        declaration
    };
    let registered = [
        declare("carve.tab", &["title", "body"]),
        declare("carve.tabs", &["tabs"]),
    ];
    let mut options = TreeReadOptions::default();
    options.extensions = &registered;
    match decode_tree(&tree.to_string(), &options) {
        Ok(_) => Ok(()),
        Err(Error::Tree(error)) => Err(error),
        Err(error) => panic!("{error:?}"),
    }
}

#[test]
fn c2_x_031_038_046_registered_extension_refusals_name_the_node() {
    let mut gate = Gate::new("registered extension refusals", HELD);
    let text = include_str!(concat!(env!("OUT_DIR"), "/clause_cases.json"));
    let mut parser = serde_json::Deserializer::from_str(text);
    parser.disable_recursion_limit();
    let corpus = Value::deserialize(&mut parser).expect("clause corpus");
    for id in ["CC-468", "CC-469", "CC-470", "CC-471", "CC-472", "CC-474"] {
        let case = corpus["cases"]
            .as_array()
            .expect("cases")
            .iter()
            .find(|case| case["id"] == id)
            .expect("clause case");
        gate.case(id, || {
            let expected = case["expected"]["refusal"]["path"]
                .as_str()
                .expect("refusal path");
            let result = read_with_tabs(&case["tree"]);
            assert!(
                matches!(&result, Err(TreeError { path, .. }) if path.starts_with(expected)),
                "{id}: {result:?}"
            );
        });
    }
    gate.finish();
}

#[test]
fn c2_x_038_rejects_a_slot_outside_the_registered_schema() {
    let text = include_str!(concat!(env!("OUT_DIR"), "/clause_cases.json"));
    let mut parser = serde_json::Deserializer::from_str(text);
    parser.disable_recursion_limit();
    let corpus = Value::deserialize(&mut parser).expect("clause corpus");
    let mut tree = corpus["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|case| case["id"] == "CC-471")
        .expect("registered extension case")["tree"]
        .clone();
    tree["children"][0]
        .as_object_mut()
        .expect("tabs node")
        .remove("props");
    assert!(read_with_tabs(&tree).is_ok(), "base tree must be valid");
    tree["extensions"][1]["slots"]
        .as_array_mut()
        .expect("declared slots")
        .push(Value::String("extra".into()));
    tree["children"][0]["slots"]["extra"] = Value::Array(vec![]);
    let result = read_with_tabs(&tree);
    assert!(
        matches!(&result, Err(TreeError { path, .. }) if path == "/children/0/slots/extra"),
        "{result:?}"
    );
}

/// carve#8679: a missing slot is refused at its node, an empty `slots` at that field.
#[test]
fn c2_x_046_a_missing_slot_of_tabs_and_a_tab_names_the_node() {
    let extension = |name: &str, slots: Option<Value>| {
        let mut node = serde_json::json!({"type": "block_extension", "name": name, "version": "1",
            "children": [], "fallback": [{"type": "paragraph", "children": [{"type": "text", "value": "x"}]}]});
        if let Some(slots) = slots {
            node["slots"] = slots;
        }
        node
    };
    let tab = |slots| extension("carve.tab", slots);
    let title = serde_json::json!({"title": [{"type": "text", "value": "A"}]});
    let empty = serde_json::json!({});
    let tabs = |tab: Value| Some(serde_json::json!({"tabs": [tab]}));
    for (slots, expected, reason) in [
        (None, "/children/0", TreeErrorReason::InvalidExtension),
        (
            Some(empty),
            "/children/0/slots",
            TreeErrorReason::InvalidExtension,
        ),
        (
            tabs(tab(None)),
            "/children/0/slots/tabs/0",
            TreeErrorReason::InvalidExtension,
        ),
        (
            tabs(tab(Some(title))),
            "/children/0/slots/tabs/0",
            TreeErrorReason::InvalidExtension,
        ),
    ] {
        let tree = serde_json::json!({"type": "document", "astVersion": "3.0", "extensions": [
            {"name": "carve.tab", "version": "1", "required": false, "slots": ["title", "body"]},
            {"name": "carve.tabs", "version": "1", "required": false, "slots": ["tabs"]},
        ], "children": [extension("carve.tabs", slots)]});
        let result = read_tree_value(tree);
        assert!(
            matches!(&result, Err(TreeError { path, reason: code, .. })
                if path == expected && *code == reason),
            "{expected}: {result:?}"
        );
    }
}
