//! The 0.2.1 typed ProseMirror boundary and standard mark handling.

use carve::api::prosemirror::{
    Declared, Mapping, Placement, PmNode, ProseMirrorOptions, from_prosemirror, to_prosemirror,
};
use carve::api::{
    Carve, Error, Options, ProseMirrorErrorReason, TreeErrorReason, TreeReadOptions, decode_tree,
};
use serde_json::json;

#[test]
fn a_declared_mapping_names_attributes_it_drops() {
    let mut entry = Declared::new(Placement::Inline, "badge");
    entry.attributes = vec!["name".into()];
    entry.ignored_attributes = vec!["tracking".into()];
    let mut mapping = Mapping::default();
    mapping.nodes.push(("badge".into(), entry.into()));
    let mut options = ProseMirrorOptions::default();
    options.mapping = mapping;
    let doc = json!({"type":"doc","content":[{"type":"paragraph","content":[
        {"type":"badge","attrs":{"name":"x","tracking":"t"}}
    ]}]});
    let saved = from_prosemirror(&Carve::new(), &doc, &options).expect("save");
    assert_eq!(saved.ignored.len(), 1);
    assert_eq!(saved.ignored[0].attribute, "tracking");
    assert_eq!(saved.ignored[0].path, "/content/0/content/0");
}

#[test]
fn malformed_mapping_uses_the_shared_error_and_reason() {
    let bad = json!({"nodes":{"badge":{"as":"div","class":"badge","ignoredAttributes":7}}});
    let error = Mapping::from_json(&bad).expect_err("invalid mapping");
    assert!(matches!(error, Error::ProseMirror {
        pointer, reason: ProseMirrorErrorReason::InvalidMapping, ..
    } if pointer == "/nodes/badge"));
}

#[test]
fn typed_editor_nodes_are_depth_checked_before_encoding() {
    let mut node = PmNode::new("text");
    node.text = Some("x".into());
    for _ in 0..700 {
        let mut parent = PmNode::new("paragraph");
        parent.content = Some(vec![node]);
        node = parent;
    }
    let mut doc = PmNode::new("doc");
    doc.content = Some(vec![node]);
    let result = from_prosemirror(&Carve::new(), &doc, &ProseMirrorOptions::default());
    assert!(matches!(result, Err(Error::Tree(error)) if error.reason == TreeErrorReason::TooDeep));
}

#[test]
fn standard_tiptap_strike_and_link_marks_are_kept_once() {
    let tree = decode_tree(
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"strike","children":[{"type":"strike","children":[{"type":"text","value":"x"}]}]}]}]}"#,
        &TreeReadOptions::default(),
    ).expect("nested marks");
    let doc = to_prosemirror(&tree, &ProseMirrorOptions::default()).expect("render");
    let marks = doc
        .doc
        .content
        .as_ref()
        .and_then(|blocks| blocks.first())
        .and_then(|block| block.content.as_ref())
        .and_then(|content| content.first())
        .and_then(|text| text.marks.as_ref())
        .expect("text marks");
    assert_eq!(marks.iter().filter(|mark| mark.name == "strike").count(), 1);
    let linked = Carve::new()
        .parse("[x](https://example.com)\n", &Options::default())
        .expect("link");
    let linked_doc = to_prosemirror(&linked, &ProseMirrorOptions::default()).expect("render link");
    let link_marks = linked_doc
        .doc
        .content
        .as_ref()
        .and_then(|blocks| blocks.first())
        .and_then(|block| block.content.as_ref())
        .and_then(|content| content.first())
        .and_then(|text| text.marks.as_ref())
        .expect("link marks");
    assert_eq!(
        link_marks.iter().filter(|mark| mark.name == "link").count(),
        1
    );
    let saved =
        from_prosemirror(&Carve::new(), &doc.doc, &ProseMirrorOptions::default()).expect("save");
    let source = Carve::new()
        .write(&saved.tree, &Default::default())
        .expect("write");
    let parsed = Carve::new()
        .parse(&source, &Options::default())
        .expect("parse");
    assert!(to_prosemirror(&parsed, &ProseMirrorOptions::default()).is_ok());
}

fn assert_unique_marks(node: &PmNode) {
    if let Some(marks) = &node.marks {
        let mut names = std::collections::BTreeSet::new();
        for mark in marks {
            assert!(names.insert(&mark.name), "duplicate mark: {}", mark.name);
        }
    }
    if let Some(children) = &node.content {
        for child in children {
            assert_unique_marks(child);
        }
    }
}

#[test]
fn one_thousand_mark_and_container_variants_keep_unique_marks() {
    let carve = Carve::new();
    let options = ProseMirrorOptions::default();
    for seed in 0..1_000 {
        let mut leaf = json!({"type":"text","value":format!("x{seed}")});
        if seed % 2 == 0 {
            leaf = json!({"type":"link","href":"https://example.com","children":[leaf]});
        }
        if seed % 5 == 0 {
            leaf = json!({"type":"strong","children":[leaf]});
        }
        for _ in 0..seed % 4 {
            leaf = json!({"type":"strike","children":[leaf]});
        }
        let mut children = vec![leaf];
        if seed % 3 == 0 {
            children.insert(0, json!({"type":"text","value":"before "}));
        }
        if seed % 7 == 0 {
            children.push(json!({"type":"text","value":" after"}));
        }
        let paragraph = json!({"type":"paragraph","children":children});
        let block = if seed % 3 == 1 {
            json!({"type":"block_quote","children":[paragraph]})
        } else if seed % 3 == 2 {
            json!({"type":"heading","level":2,"children":children})
        } else {
            paragraph
        };
        let tree_json = json!({"type":"document","astVersion":"3.0","children":[block]});
        let tree = decode_tree(&tree_json.to_string(), &TreeReadOptions::default())
            .expect("generated tree");
        let doc = to_prosemirror(&tree, &options).expect("render");
        assert_unique_marks(&doc.doc);
        let saved = from_prosemirror(&carve, &doc.doc, &options).expect("save");
        let source = carve
            .write(&saved.tree, &Default::default())
            .expect("write");
        assert!(source.contains(&format!("x{seed}")), "seed {seed}");
    }
}
