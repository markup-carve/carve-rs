//! C2-A-165: the generated node types read and write every oracle tree of the
//! specification examples without losing a field.
use crate::common;
use crate::holds;

use carve::ast::owned::Node;
use holds::{Gate, Holds};

/// `(example id, cause)` of the oracle trees.
const ORACLE_HELD: Holds = &[];

/// `(tree id, cause)` of the supplied trees.
const SUPPLIED_HELD: Holds = &[];

#[test]
fn c2_a_165_generated_types_round_trip_oracle_trees() {
    let mut gate = Gate::new("oracle trees", ORACLE_HELD);
    for ex in common::examples() {
        let mut failures = Vec::new();
        match carve::ast::owned::wire::from_value::<Node>(ex.oracle_tree.clone()) {
            Ok(node) => {
                let back = carve::ast::owned::wire::to_value(&node).unwrap_or_default();
                if common::sorted(&back) != common::sorted(&ex.oracle_tree) {
                    failures.push(format!("{}: differs", ex.id));
                }
                // The arena types write the same JSON as the owned ones.
                let arena = carve::Arena::new();
                let in_arena = node.in_arena(&arena);
                let again = serde_json::to_value(&in_arena).unwrap_or_default();
                if again != back {
                    failures.push(format!("{}: arena tree differs", ex.id));
                }
            }
            Err(e) => failures.push(format!("{}: {e}", ex.id)),
        }
        gate.problems(&ex.id, &failures);
    }
    gate.finish();
}

/// The supplied trees of the tree gate (`spec-trees/nodes.json`) read into the
/// generated types and write back unchanged.
#[test]
fn c2_a_165_generated_types_round_trip_supplied_trees() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/spec-trees/nodes.json"
    ))
    .unwrap();
    let v = common::parse_json(&text);
    let mut gate = Gate::new("supplied trees", SUPPLIED_HELD);
    for t in v["trees"].as_array().into_iter().flatten() {
        let id = t["id"].as_str().unwrap_or("");
        let mut failures = Vec::new();
        match carve::ast::owned::wire::from_value::<Node>(t["tree"].clone()) {
            Ok(node) => {
                let back = carve::ast::owned::wire::to_value(&node).unwrap_or_default();
                if common::sorted(&back) != common::sorted(&t["tree"]) {
                    failures.push(format!("{id}: differs"));
                }
            }
            Err(e) => failures.push(format!("{id}: {e}")),
        }
        gate.problems(id, &failures);
    }
    gate.finish();
}

#[test]
fn typed_nested_fields_keep_the_ast_wire_form() {
    use carve::api::ast::{Dir, MetadataValue, Node as OwnedNode, Stage};

    let input = serde_json::json!({
        "type": "document",
        "astVersion": "3.0",
        "children": [
            {"type": "paragraph", "children": [{"type": "text", "value": "hello", "dir": "rtl"}]},
            {"type": "citation", "key": "source", "namespace": "citation",
             "locator": {"label": "page", "children": [{"type": "text", "value": "4"}]}},
            {"type": "include", "path": "part.crv",
             "options": {"cols": ["name", "value"], "shift": "auto", "code": true}}
        ],
        "metadata": {
            "title": [{"type": "text", "value": "Title",
                       "data": {"example.item": {"type": "text", "origin": "source"}}}],
            "bibliography": {"containerTitle": [{"type": "text", "value": "Journal"}]},
            "headers": [{"placement": "first", "children": [
                {"type": "paragraph", "children": [{"type": "text", "value": "Header"}]}
            ]}],
            "fields": {"count": {"kind": "number", "value": 4},
                       "items": {"kind": "list", "value": [{"kind": "boolean", "value": true}]},
                       "inline": {"kind": "inlines", "value": [{"type": "text", "value": "note"}]}}
        },
        "extensions": [{"name": "example.widget", "required": false, "version": "1", "slots": []}],
        "resources": [{"id": "image", "mediaType": "image/png",
                       "digest": format!("sha256:{}", "a".repeat(64)), "size": 4}],
        "stages": ["includeExpansion", "referenceResolution"]
    });
    let node: OwnedNode =
        carve::ast::owned::wire::from_value(input.clone()).expect("typed field is present");
    let OwnedNode::Document(document) = &node else {
        panic!("document expected")
    };
    assert_eq!(
        document.stages.as_ref().expect("typed field is present")[0],
        Stage::IncludeExpansion
    );
    assert_eq!(
        document.resources.as_ref().expect("typed field is present")[0].media_type,
        "image/png"
    );
    assert_eq!(
        document
            .extensions
            .as_ref()
            .expect("typed field is present")[0]
            .name,
        "example.widget"
    );
    assert!(matches!(
        document
            .metadata
            .as_ref()
            .expect("typed field is present")
            .fields
            .as_ref()
            .expect("typed field is present")["count"],
        MetadataValue::Number(_)
    ));
    let OwnedNode::Paragraph(paragraph) = &document.children[0] else {
        panic!("paragraph expected")
    };
    let OwnedNode::Text(text) = &paragraph.children[0] else {
        panic!("text expected")
    };
    assert_eq!(text.dir.as_deref(), Some(&Dir::Rtl));
    let OwnedNode::Citation(citation) = &document.children[1] else {
        panic!("citation expected")
    };
    assert_eq!(
        citation
            .locator
            .as_ref()
            .expect("locator exists")
            .label
            .as_deref(),
        Some("page")
    );
    let OwnedNode::Include(include) = &document.children[2] else {
        panic!("include expected")
    };
    assert!(matches!(
        &include.options.as_ref().expect("options exist").shift,
        Some(carve::api::ast::IncludeShift::Auto(_))
    ));
    assert_eq!(
        carve::ast::owned::wire::to_value(&node).expect("typed field is present"),
        input
    );
    let arena = carve::Arena::new();
    let arena_node = node.in_arena(&arena);
    assert_eq!(
        serde_json::to_value(&arena_node).expect("typed field is present"),
        input
    );
    assert_eq!(
        carve::ast::owned::wire::to_value(&arena_node.owned()).expect("typed field is present"),
        input
    );
}
