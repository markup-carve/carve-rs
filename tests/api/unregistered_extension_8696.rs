//! Without a registration a reader applies the AST schema and no rule of the catalog (carve#8696),
//! and an empty optional field of an extension node is `invalid-extension` (carve#8695).

use carve::api::extension::ExtensionDeclaration;
use carve::api::{Error, TreeErrorReason, TreeReadOptions, decode_tree};
use serde_json::{Value, json};

fn declarations() -> Vec<ExtensionDeclaration> {
    [
        ("carve.details", &["title", "body"][..]),
        ("carve.tab", &["title", "body"]),
        ("carve.tabs", &["tabs"]),
    ]
    .into_iter()
    .map(|(name, slots)| {
        let mut declaration = ExtensionDeclaration::new(name, "1");
        declaration.slots = slots.iter().map(ToString::to_string).collect();
        declaration
    })
    .collect()
}

fn refusal(
    child: &Value,
    registered: &[ExtensionDeclaration],
) -> Option<(String, TreeErrorReason)> {
    let extensions: Vec<_> = declarations()
        .iter()
        .map(|known| json!({"name": known.name, "version": "1", "required": false, "slots": known.slots}))
        .collect();
    let tree = json!({"type": "document", "astVersion": "3.0", "extensions": extensions, "children": [child]});
    let mut options = TreeReadOptions::default();
    options.extensions = registered;
    match decode_tree(&tree.to_string(), &options) {
        Ok(_) => None,
        Err(Error::Tree(error)) => Some((error.path, error.reason)),
        Err(error) => panic!("{error:?}"),
    }
}

fn text() -> Value {
    json!([{"type": "text", "value": "x"}])
}

fn blocks() -> Value {
    json!([{"type": "paragraph", "children": text()}])
}

fn node(name: &str, fields: Value) -> Value {
    let mut node = json!({"type": "block_extension", "name": name, "version": "1",
        "children": [], "fallback": blocks()});
    let Value::Object(fields) = fields else {
        panic!("fields of {name}");
    };
    for (key, value) in fields {
        node[key] = value;
    }
    node
}

fn tab() -> Value {
    node(
        "carve.tab",
        json!({"slots": {"title": text(), "body": blocks()}}),
    )
}

#[test]
fn a_reader_that_does_not_know_the_extension_accepts_its_node() {
    let body = json!({"body": blocks()});
    for child in [
        node("carve.details", json!({})),
        node(
            "carve.details",
            json!({"slots": body, "props": {"zz": "x"}}),
        ),
        tab(),
        node("carve.details", json!({"slots": {"body": [tab()]}})),
        node("carve.tabs", json!({"slots": {"tabs": [tab()]}})),
    ] {
        assert_eq!(refusal(&child, &[]), None, "{child}");
    }
    let refused = Some(("/children/0".to_string(), TreeErrorReason::InvalidExtension));
    for child in [node("carve.details", json!({})), tab()] {
        assert_eq!(refusal(&child, &declarations()), refused, "{child}");
    }
}

#[test]
fn the_ast_schema_of_tabs_and_tab_holds_without_a_registration() {
    let details = node("carve.details", json!({"slots": {"body": blocks()}}));
    let no_body = node("carve.tab", json!({"slots": {"title": text()}}));
    let extension = TreeErrorReason::InvalidExtension;
    for (child, path, reason) in [
        (node("carve.tabs", json!({})), "", extension),
        (
            node("carve.tabs", json!({"slots": {"tabs": []}})),
            "/slots/tabs",
            extension,
        ),
        (
            node("carve.tabs", json!({"slots": {"tabs": [details]}})),
            "/slots/tabs/0/name",
            extension,
        ),
        (
            node("carve.tabs", json!({"slots": {"tabs": [no_body]}})),
            "/slots/tabs/0",
            extension,
        ),
    ] {
        let expected = Some((format!("/children/0{path}"), reason));
        assert_eq!(refusal(&child, &[]), expected, "{child}");
    }
}

/// C2-A-058
#[test]
fn an_empty_optional_field_is_an_invalid_extension() {
    for (field, empty) in [
        ("slots", json!({})),
        ("props", json!({})),
        ("payload", json!([])),
        ("resourceIds", json!([])),
    ] {
        let mut child = node("carve.details", json!({"slots": {"body": blocks()}}));
        child[field] = empty;
        let expected = Some((
            format!("/children/0/{field}"),
            TreeErrorReason::InvalidExtension,
        ));
        for registered in [vec![], declarations()] {
            assert_eq!(refusal(&child, &registered), expected, "{field}");
        }
    }
}

/// C2-T-005: every JSON call that reads a tree takes the extensions of its options as the registered ones.
#[test]
fn the_json_calls_register_the_extensions_of_their_options() {
    let extensions = json!([{"name": "carve.tab", "version": "1", "required": false, "slots": ["title", "body"]}]);
    let tree = json!({"type": "document", "astVersion": "3.0", "extensions": extensions, "children": [tab()]});
    for call in ["validateTree", "decodeTree", "renderWithDiagnostics"] {
        let mut request = json!({"call": call, "tree": tree, "json": tree.to_string()});
        let reply = |request: &Value| -> Value {
            serde_json::from_str(&carve::api::json::call(&request.to_string())).expect("reply")
        };
        assert!(reply(&request).get("ok").is_some(), "{call}");
        request["options"] = json!({"extensions": ["carve.tabs"]});
        let error = reply(&request)["error"].clone();
        assert_eq!(error["path"], "/children/0", "{call}: {error}");
        assert_eq!(error["reason"], "invalid-extension", "{call}: {error}");
    }
}
