//! `Tree::try_from_document` reads an owned AST back through the reader checks.

use carve::api::{self, ParseOptions, Tree, TreeReadOptions};

#[test]
fn an_owned_document_reads_back_as_the_same_tree() {
    let tree = api::parse("# Title\n\nSome *text*.\n", &ParseOptions::default()).unwrap();
    let again = Tree::try_from_document(tree.document(), &TreeReadOptions::default()).unwrap();
    assert_eq!(api::encode_tree(&again), api::encode_tree(&tree));
}

#[test]
fn an_edited_document_reads_back_with_the_edit() {
    let tree = api::parse("one\n\ntwo\n", &ParseOptions::default()).unwrap();
    let mut document = tree.into_document();
    document.children.truncate(1);
    let edited = Tree::try_from_document(&document, &TreeReadOptions::default()).unwrap();
    assert_eq!(edited.document().children.len(), 1);
}

#[test]
fn the_source_length_survives_a_source_longer_than_its_tree() {
    let tree = api::parse(&" ".repeat(100_000), &ParseOptions::default()).unwrap();
    let again = Tree::try_from_document(tree.document(), &TreeReadOptions::default()).unwrap();
    assert_eq!(
        again.document().src_byte_length,
        tree.document().src_byte_length
    );
    assert_eq!(api::encode_tree(&again), api::encode_tree(&tree));
}

#[test]
fn the_reader_nul_replacement_survives_the_conversion() {
    let tree = api::parse("x\n", &ParseOptions::default()).unwrap();
    let json = api::encode_tree(&tree).replace("\"x\"", "\"a\\u0000b\"");
    let decoded = api::decode_tree(&json, &TreeReadOptions::default()).unwrap();
    let edited = api::decode_tree(&json, &TreeReadOptions::default())
        .unwrap()
        .into_document();
    let mut document = edited;
    document.src_byte_length = decoded.document().src_byte_length;
    let again = Tree::try_from_document(&document, &TreeReadOptions::default()).unwrap();
    assert!(!api::encode_tree(&again).contains("\\u0000"));
}
