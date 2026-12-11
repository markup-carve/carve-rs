//! The 0.2.1 typed `ProseMirror` boundary and standard mark handling.

use std::sync::Arc;

use carve::api::ast;
use carve::api::extension::{Extension, ExtensionDeclaration};
use carve::api::prosemirror::{
    Callback, Declared, Mapping, Placement, PmNode, ProseMirrorOptions, from_prosemirror,
    to_prosemirror,
};
use carve::api::{
    Carve, Error, ErrorCategory, ParseOptions, ProseMirrorErrorReason, TreeErrorReason,
    TreeReadOptions, WriteOptions, decode_tree,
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
    assert_eq!(error.category(), ErrorCategory::Usage);
    assert!(matches!(error, Error::ProseMirror {
        pointer, reason: ProseMirrorErrorReason::InvalidMapping, ..
    } if pointer == "/nodes/badge"));
}

#[test]
fn mapping_callback_failure_keeps_the_mapping_root_pointer() {
    let to_tree: carve::api::prosemirror::ToTree =
        Arc::new(|_, _| Err(Error::prosemirror_mapping("", "invalid callback mapping")));
    let from_tree: carve::api::prosemirror::FromTree = Arc::new(|_, _| Ok(None));
    let mut mapping = Mapping::default();
    mapping
        .nodes
        .push(("bad".into(), Callback::new(to_tree, from_tree).into()));
    let mut options = ProseMirrorOptions::default();
    options.mapping = mapping;
    let doc = json!({"type":"doc","content":[{"type":"bad"}]});
    let error = from_prosemirror(&Carve::new(), &doc, &options).expect_err("mapping refusal");
    assert!(matches!(error, Error::ProseMirror {
        pointer, reason: ProseMirrorErrorReason::InvalidMapping, ..
    } if pointer.is_empty()));
}

#[test]
fn render_callback_failure_uses_render_reason_and_category() {
    let to_tree: carve::api::prosemirror::ToTree =
        Arc::new(|_, _| Ok(ast::Node::Div(Box::default())));
    let from_tree: carve::api::prosemirror::FromTree =
        Arc::new(|_, _| Err(Error::prosemirror_document("", "render refused")));
    let mut mapping = Mapping::default();
    mapping.nodes = vec![("refusal".into(), Callback::new(to_tree, from_tree).into())];
    let mut options = ProseMirrorOptions::default();
    options.mapping = mapping;
    let tree = Carve::new()
        .parse("hello\n", &ParseOptions::default())
        .expect("parse");
    let error = to_prosemirror(&tree, &options).expect_err("render refusal");
    assert_eq!(error.category(), ErrorCategory::RenderLoss);
    assert!(matches!(
        error,
        Error::ProseMirror {
            reason: ProseMirrorErrorReason::RenderRefused,
            ..
        }
    ));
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
        .parse("[x](https://example.com)\n", &ParseOptions::default())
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
        .write(&saved.tree, &WriteOptions::default())
        .expect("write");
    let parsed = Carve::new()
        .parse(&source, &ParseOptions::default())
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
            .write(&saved.tree, &WriteOptions::default())
            .expect("write");
        assert!(source.contains(&format!("x{seed}")), "seed {seed}");
    }
}

fn poll_options() -> ProseMirrorOptions {
    let to_tree: carve::api::prosemirror::ToTree = Arc::new(|node, ctx| {
        assert_eq!(ctx.position(), Placement::Block);
        let mut children = ctx.blocks(node.content.as_deref().unwrap_or(&[]))?;
        if let Some(ast::Node::Paragraph(paragraph)) = children.first_mut()
            && let Some(ast::Node::Text(text)) = paragraph.children.first_mut()
            && text.value.as_str() == "edit me"
        {
            text.value = "edited".into();
        }
        if let Some(ast::Node::BlockQuote(quote)) = children.first_mut() {
            quote.id = Some("edited".into());
            if quote.children.len() == 2 {
                quote.children.reverse();
            }
        }
        let mut attrs = ast::Attrs::default();
        attrs.classes = vec!["poll".into()];
        let mut div = ast::Div::default();
        div.attrs = Some(Box::new(attrs));
        div.children = children.into();
        Ok(ast::Node::Div(Box::new(div)))
    });
    let from_tree: carve::api::prosemirror::FromTree = Arc::new(|node, ctx| {
        let ast::Node::Div(div) = node else {
            return Ok(None);
        };
        if !div
            .attrs
            .as_ref()
            .is_some_and(|attrs| attrs.classes.iter().any(|c| c.as_str() == "poll"))
        {
            return Ok(None);
        }
        let content = ctx.blocks(div.children.as_ref())?;
        let mut pm = PmNode::new("poll");
        pm.content = Some(content);
        Ok(Some(pm))
    });
    let mut options = ProseMirrorOptions::default();
    let mut mapping = Mapping::default();
    mapping.nodes = vec![("poll".into(), Callback::new(to_tree, from_tree).into())];
    mapping.marks = Vec::new();
    options.mapping = mapping;
    options
}

#[test]
fn callback_entries_convert_both_ways() {
    let options = poll_options();
    let doc = json!({"type": "doc", "content": [{"type": "poll", "content": [
        {"type": "paragraph", "content": [{"type": "text", "text": "Lunch?"}]}]}]});
    let carve = Carve::new();
    let saved = from_prosemirror(&carve, &doc, &options).expect("convert");
    let source = carve
        .write(&saved.tree, &WriteOptions::default())
        .expect("write");
    assert_eq!(source, "::: poll\nLunch?\n:::\n");
    let report = from_prosemirror(&carve, &doc, &options).expect("report");
    assert_eq!(
        report.pointer_for("/children/0/children/0"),
        Some("/content/0/content/0")
    );
    let nested = json!({"type":"doc","content":[{"type":"poll","content":[
        {"type":"blockquote","content":[{"type":"blockquote","content":[
            {"type":"paragraph","content":[{"type":"text","text":"deep"}]}
        ]}]}
    ]}]});
    let report = from_prosemirror(&carve, &nested, &options).expect("nested quote child");
    assert_eq!(
        report.pointer_for("/children/0/children/0"),
        Some("/content/0/content/0")
    );
    let tree = carve
        .parse(&source, &ParseOptions::default())
        .expect("parse");
    let loaded = to_prosemirror(&tree, &options).expect("render");
    assert_eq!(
        serde_json::to_value(&loaded.doc).expect("editor node")["content"][0]["type"],
        "poll"
    );
    assert_eq!(
        serde_json::to_value(&loaded.doc).expect("editor node")["content"][0]["content"][0]["content"]
            [0]["text"],
        "Lunch?"
    );
}

#[test]
fn callback_children_keep_editor_pointers() {
    let options = poll_options();
    let carve = Carve::new();
    let repeated = json!({"type":"doc","content":[{"type":"poll","content":[
        {"type":"paragraph","content":[{"type":"text","text":"same"}]},
        {"type":"paragraph","content":[{"type":"text","text":"same"}]}
    ]}]});
    let report = from_prosemirror(&carve, &repeated, &options).expect("repeated siblings");
    assert!(!report.pointers.contains_key("/children/0/children/0"));
    assert!(!report.pointers.contains_key("/children/0/children/1"));
    assert_eq!(
        report.pointer_for("/children/0/children/0"),
        Some("/content/0")
    );
    let edited = json!({"type":"doc","content":[{"type":"poll","content":[
        {"type":"paragraph","content":[{"type":"text","text":"edit me"}]}
    ]}]});
    let report = from_prosemirror(&carve, &edited, &options).expect("edited child");
    assert_eq!(
        report.pointer_for("/children/0/children/0"),
        Some("/content/0/content/0")
    );
    let malformed = json!({"type":"doc","content":[{"type":"poll","attrs":"bad"}]});
    assert!(
        matches!(from_prosemirror(&carve, &malformed, &options), Err(Error::ProseMirror {
        pointer, ..
    }) if pointer == "/content/0")
    );
}

#[test]
fn callback_reordered_descendants_keep_editor_pointers() {
    let doc = json!({"type":"doc","content":[{"type":"poll","content":[
        {"type":"blockquote","content":[
            {"type":"paragraph","content":[{"type":"text","text":"first"}]},
            {"type":"paragraph","content":[{"type":"text","text":"second"}]}
        ]}
    ]}]});
    let report = from_prosemirror(&Carve::new(), &doc, &poll_options()).expect("reordered child");
    assert_eq!(
        report.pointer_for("/children/0/children/0/children/0"),
        Some("/content/0/content/0/content/1")
    );
    assert_eq!(
        report.pointer_for("/children/0/children/0/children/1"),
        Some("/content/0/content/0/content/0")
    );
}

#[test]
fn ambiguous_edited_siblings_keep_only_the_parent_pointer() {
    let to_tree: carve::api::prosemirror::ToTree = Arc::new(|node, ctx| {
        let mut children = ctx.blocks(node.content.as_deref().unwrap_or(&[]))?;
        children.reverse();
        for child in &mut children {
            if let ast::Node::Paragraph(paragraph) = child
                && let Some(ast::Node::Text(text)) = paragraph.children.first_mut()
            {
                text.value = "edited".into();
            }
        }
        let mut div = ast::Div::default();
        div.children = children.into();
        Ok(ast::Node::Div(Box::new(div)))
    });
    let from_tree: carve::api::prosemirror::FromTree = Arc::new(|_, _| Ok(None));
    let mut mapping = Mapping::default();
    mapping
        .nodes
        .push(("ambiguous".into(), Callback::new(to_tree, from_tree).into()));
    let mut options = ProseMirrorOptions::default();
    options.mapping = mapping;
    let doc = json!({"type":"doc","content":[{"type":"ambiguous","content":[
        {"type":"paragraph","content":[{"type":"text","text":"first"}]},
        {"type":"paragraph","content":[{"type":"text","text":"second"}]}
    ]}]});
    let report = from_prosemirror(&Carve::new(), &doc, &options).expect("ambiguous children");
    assert!(!report.pointers.contains_key("/children/0/children/0"));
    assert!(!report.pointers.contains_key("/children/0/children/1"));
    assert_eq!(
        report.pointer_for("/children/0/children/0"),
        Some("/content/0")
    );
}

#[test]
fn callback_keeps_pointer_named_data_in_extension_payloads() {
    let to_tree: carve::api::prosemirror::ToTree = Arc::new(|node, ctx| {
        let children = ctx.blocks(node.content.as_deref().unwrap_or(&[]))?;
        let Some(ast::Node::BlockExtension(extension)) = children.first() else {
            panic!("expected extension child");
        };
        let pointer = extension
            .payload
            .as_ref()
            .and_then(|items| items.first())
            .and_then(|item| item.value.get("$pointer"))
            .and_then(|value| value.as_str());
        assert_eq!(pointer, Some("user-value"));
        Ok(ast::Node::Div(Box::default()))
    });
    let from_tree: carve::api::prosemirror::FromTree = Arc::new(|_, _| Ok(None));
    let mut mapping = Mapping::default();
    mapping.nodes.push((
        "payloadHost".into(),
        Callback::new(to_tree, from_tree).into(),
    ));
    let mut options = ProseMirrorOptions::default();
    options.mapping = mapping;
    let doc = json!({"type":"doc","content":[{"type":"payloadHost","content":[
        {"type":"carveBlock","attrs":{"carve":{
            "type":"block_extension","name":"x.sample","version":"1",
            "children":[],"fallback":[],"payload":[{"format":"application/json","value":{
                "type":"item","$pointer":"user-value"
            }}]
        }}}
    ]}]});
    from_prosemirror(&Carve::new(), &doc, &options).expect("preserve payload data");
}

#[test]
fn callback_slot_children_keep_editor_pointers() {
    let to_tree: carve::api::prosemirror::ToTree = Arc::new(|node, ctx| {
        let children = ctx.blocks(node.content.as_deref().unwrap_or(&[]))?;
        let mut slots = ast::ExtensionSlots::new();
        slots.insert("body", children);
        let mut extension = ast::BlockExtension::default();
        extension.name = "example.widget".into();
        extension.version = "1".into();
        extension.slots = Some(slots);
        Ok(ast::Node::BlockExtension(Box::new(extension)))
    });
    let from_tree: carve::api::prosemirror::FromTree = Arc::new(|_, _| Ok(None));
    let mut mapping = Mapping::default();
    mapping
        .nodes
        .push(("slotHost".into(), Callback::new(to_tree, from_tree).into()));
    let mut options = ProseMirrorOptions::default();
    options.mapping = mapping;
    let mut declaration = ExtensionDeclaration::new("example.widget", "1");
    declaration.required = true;
    declaration.slots = vec!["body".into()];
    let mut carve = Carve::new();
    carve
        .register_extension(Extension::new(declaration))
        .expect("register extension");
    let doc = json!({"type":"doc","attrs":{"carve":{"extensions":[{
        "name":"example.widget","version":"1","required":true,"slots":["body"]
    }]}},"content":[{"type":"slotHost","content":[{
        "type":"paragraph","content":[{"type":"text","text":"slot"}]
    }]}]});
    let saved = from_prosemirror(&carve, &doc, &options).expect("save slot child");
    assert_eq!(
        saved.pointer_for("/children/0/slots/body/0"),
        Some("/content/0/content/0")
    );
}
