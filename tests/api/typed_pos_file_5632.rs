//! A typed node keeps `pos.file` (C2-A-142, C2-N-019), and the owned AST has
//! no serde boundary of its own beside `decode_tree` and `encode_tree`
//! (C2-A-188, carve-rs#5632).

use carve::api::ast::Node;
use carve::api::{self, RenderOptions};
use carve::include::{Cause, Includes, Request};
use std::sync::Arc;

fn included(source: &'static str, file: &'static str, text: &'static str) -> api::Tree {
    let mut includes = Includes::new(Arc::new(move |request: &Request<'_>| {
        ((request.path == file)
            .then(|| (text.as_bytes().to_vec(), request.path.to_string()))
            .ok_or(Cause::NotFound))
        .map(|(text, id)| carve::api::IncludeAnswer::new(text, id))
    }));
    includes.file = None;
    let mut options = RenderOptions::default();
    options.includes = Some(includes);
    api::parse(source, &options.parse_options()).expect("parse")
}

fn files(nodes: &[Node], out: &mut Vec<(String, Option<String>)>) {
    for node in nodes {
        if let Some(pos) = node.pos() {
            out.push((
                node.type_name().to_string(),
                pos.file.as_ref().map(ToString::to_string),
            ));
        }
        if let Some(children) = node.children() {
            files(children, out);
        }
    }
}

#[test]
fn an_included_node_carries_its_file_in_the_typed_tree() {
    let tree = included("Top.\n\n{{ b.crv }}\n", "b.crv", "Inner.\n");
    let mut got = Vec::new();
    files(&tree.document().children, &mut got);
    let inner: Vec<_> = got
        .iter()
        .filter(|(_, file)| file.as_deref() == Some("b.crv"))
        .map(|(kind, _)| kind.as_str())
        .collect();
    assert_eq!(inner, ["paragraph", "text"], "{got:?}");
    assert!(
        got.iter()
            .filter(|(_, file)| file.is_none())
            .any(|(kind, _)| kind == "paragraph"),
        "{got:?}"
    );
}

#[test]
fn an_arena_round_trip_keeps_the_included_file() {
    let tree = included("Top.\n\n{{ b.crv }}\n", "b.crv", "Inner *x*.\n");
    let view = api::Carve::new()
        .render_view_tree(&tree, &RenderOptions::default())
        .expect("view");
    let mut got = Vec::new();
    files(&view.document().children, &mut got);
    let mut direct = Vec::new();
    files(&tree.document().children, &mut direct);
    assert_eq!(got, direct);
    assert!(
        got.iter()
            .any(|(kind, file)| kind == "strong" && file.as_deref() == Some("b.crv")),
        "{got:?}"
    );
}

#[test]
fn decode_tree_reads_pos_file_into_the_typed_tree() {
    let json = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","pos":{"startLine":1,"endLine":1,"startColumn":1,"endColumn":3,"startOffset":0,"endOffset":2,"file":"a.crv"},"children":[{"type":"text","value":"Hi"}]}]}"#;
    let tree = api::decode_tree(json, &api::TreeReadOptions::default()).expect("tree");
    let Some(Node::Paragraph(p)) = tree.document().children.first() else {
        panic!("paragraph");
    };
    let pos = p.pos.as_ref().expect("pos");
    assert_eq!(pos.file.as_deref(), Some("a.crv"));
    assert_eq!((pos.start(), pos.end()), (0, 2));
    assert!(api::encode_tree(&tree).contains(r#""file":"a.crv""#));
}
