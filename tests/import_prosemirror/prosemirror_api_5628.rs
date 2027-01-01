//! The 0.2.1 shape of the ProseMirror bridge API (carve-rs#5628): the host
//! takes part in the save, refusals carry a pointer, mapping entries and kit
//! names are typed.

// ProseMirror and Tiptap are product names, not code.
#![allow(clippy::doc_markdown)]

use std::sync::Arc;

use carve::api::extension::{Extension, ExtensionDeclaration};
use carve::api::prosemirror::{
    Callback, Declared, FromTree, Mapping, MappingEntry, Placement, ProseMirrorOptions, ToTree,
    carve_type_for, from_prosemirror, prosemirror_names, to_prosemirror,
};
use carve::api::{Carve, Error, ParseOptions, WriteOptions};
use serde_json::json;

fn options_with(mapping: Mapping) -> ProseMirrorOptions {
    let mut options = ProseMirrorOptions::default();
    options.mapping = mapping;
    options
}

#[test]
fn a_save_reads_the_tree_with_the_host_extensions() {
    let mut declaration = ExtensionDeclaration::new("example.widget", "1");
    declaration.required = true;
    declaration.slots = vec!["body".into()];
    let doc = json!({
        "type": "doc",
        "attrs": {"carve": {"extensions": [{
            "name": "example.widget", "version": "1", "required": true, "slots": ["body"]
        }]}},
        "content": [{"type": "paragraph", "content": [{"type": "text", "text": "a"}]}],
    });
    let options = ProseMirrorOptions::default();
    assert!(matches!(
        from_prosemirror(&Carve::new(), &doc, &options),
        Err(Error::Tree(_))
    ));
    let mut host = Carve::new();
    host.register_extension(Extension::new(declaration))
        .expect("register");
    let saved = from_prosemirror(&host, &doc, &options).expect("registered host");
    // C2-W-167: no node uses the declaration, so the source does not give it back.
    let written = host
        .write_with_diagnostics(&saved.tree, &WriteOptions::default())
        .expect("write");
    let [loss] = written.diagnostics.as_slice() else {
        panic!("{:?}", written.diagnostics)
    };
    assert_eq!(
        (written.source.as_str(), loss.path.as_deref()),
        ("a\n", Some("/extensions"))
    );
}

#[test]
fn text_and_value_input_save_the_same_tree() {
    let carve = Carve::new();
    let options = ProseMirrorOptions::default();
    let tree = carve
        .parse("# a\n\n- b *c*\n", &ParseOptions::default())
        .expect("parse");
    let doc = to_prosemirror(&tree, &options).expect("render");
    let from_text = from_prosemirror(&carve, &doc.json(), &options).expect("text");
    let from_value = from_prosemirror(&carve, &doc.doc, &options).expect("value");
    let write = |t| carve.write(t, &WriteOptions::default()).expect("write");
    assert_eq!(write(&from_text.tree), write(&from_value.tree));
    assert_eq!(from_text.origins, [Some(0usize), Some(1)]);
    assert_eq!(from_text.pointers, from_value.pointers);
}

#[test]
fn a_refusal_names_the_node_or_mark() {
    let carve = Carve::new();
    let options = ProseMirrorOptions::default();
    let mark = json!({"type": "doc", "content": [{"type": "paragraph", "content": [
        {"type": "text", "text": "x", "marks": [{"type": "bold"}, {"type": "textStyle"}]}]}]});
    let Err(Error::ProseMirror {
        pointer, message, ..
    }) = from_prosemirror(&carve, &mark, &options)
    else {
        panic!("an unmapped mark is refused");
    };
    assert_eq!(pointer, "/content/0/content/0/marks/1");
    assert_eq!(
        message,
        "ProseMirrorToCarve: no Carve node for the ProseMirror mark \"textStyle\""
    );
    let inline = json!({"type": "doc", "content": [{"type": "paragraph", "content": [
        {"type": "text", "text": "x"}, {"type": "emoji"}]}]});
    assert!(matches!(
        from_prosemirror(&carve, &inline, &options),
        Err(Error::ProseMirror { pointer, .. }) if pointer == "/content/0/content/1"
    ));
    assert!(matches!(
        from_prosemirror(&carve, "[1", &options),
        Err(Error::ProseMirror { pointer, .. }) if pointer.is_empty()
    ));
}

#[test]
fn a_callback_refusal_gets_the_pointer_of_its_node() {
    let to_tree: ToTree =
        Arc::new(|_, _| Err(Error::prosemirror_document("", "the poll has no question")));
    let from_tree: FromTree = Arc::new(|_, _| Ok(None));
    let mut mapping = Mapping::default();
    mapping.nodes = vec![("poll".into(), Callback::new(to_tree, from_tree).into())];
    let doc = json!({"type": "doc", "content": [
        {"type": "paragraph", "content": [{"type": "text", "text": "a"}]},
        {"type": "poll"},
    ]});
    let error = from_prosemirror(&Carve::new(), &doc, &options_with(mapping)).expect_err("refused");
    assert_eq!(
        error,
        Error::prosemirror_document("/content/1", "the poll has no question")
    );
    assert_eq!(error.to_string(), "the poll has no question");
}

#[test]
fn a_malformed_mapping_names_its_entry() {
    for (mapping, at) in [
        (
            json!({"nodes": {"x": {"as": "p", "class": "x"}}}),
            "/nodes/x",
        ),
        (
            json!({"marks": {"a/b": {"as": "div", "class": "x"}}}),
            "/marks/a~1b",
        ),
        (json!({"nodes": [1]}), "/nodes"),
        (json!(["x"]), ""),
    ] {
        let Err(Error::ProseMirror { pointer, .. }) = Mapping::from_json(&mapping) else {
            panic!("{mapping} is refused");
        };
        assert_eq!(pointer, at, "{mapping}");
    }
    let mut mapping = Mapping::default();
    mapping.marks = vec![("m".into(), Declared::new(Placement::Block, "m").into())];
    assert!(matches!(
        mapping.check(),
        Err(Error::ProseMirror { pointer, .. }) if pointer == "/marks/m"
    ));
}

#[test]
fn a_declared_entry_built_in_rust_is_the_json_entry() {
    let json = Mapping::from_json(&json!({"nodes": {"placeholderToken": {
        "as": "span", "class": "placeholder", "attributes": ["name"]
    }}}))
    .expect("mapping");
    let mut declared = Declared::new(Placement::Inline, "placeholder");
    declared.attributes = vec!["name".into()];
    let MappingEntry::Declared(from_json) = &json.nodes[0].1 else {
        panic!("a declared entry");
    };
    assert_eq!(from_json, &declared);
    let mut built = Mapping::default();
    built.nodes = vec![("placeholderToken".into(), declared.into())];
    let doc = json!({"type": "doc", "content": [{"type": "paragraph", "content": [
        {"type": "text", "text": "Dear "},
        {"type": "placeholderToken", "attrs": {"name": "first"}},
    ]}]});
    let carve = Carve::new();
    let source = |options: &ProseMirrorOptions| {
        let saved = from_prosemirror(&carve, &doc, options).expect("save");
        carve
            .write(&saved.tree, &WriteOptions::default())
            .expect("write")
    };
    assert_eq!(source(&options_with(built)), source(&options_with(json)),);
    assert_eq!(Placement::Block.tree_type(), "div");
    assert_eq!(Placement::Inline.tree_type(), "span");
}

#[test]
fn kit_names_are_named_pairs() {
    let names = prosemirror_names();
    let header = names
        .iter()
        .find(|n| n.prosemirror == "tableHeader")
        .expect("tableHeader");
    assert_eq!(header.tree_type, "table_cell");
    for name in names {
        assert_eq!(carve_type_for(name.prosemirror), Some(name.tree_type));
        assert_eq!(
            names
                .iter()
                .filter(|n| n.prosemirror == name.prosemirror)
                .count(),
            1,
            "{}",
            name.prosemirror
        );
    }
}
