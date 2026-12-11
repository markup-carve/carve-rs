//! A typed tree keeps every `pos.file` through the arena, not only the ones an
//! expanded include gives back (C2-A-142, C2-T-054, carve-rs#5666).

use carve::api::ast::{Node, Pos};
use carve::api::{self, Carve, RenderOptions};
use carve::include::{Cause, Includes, Request};
use std::sync::Arc;

fn positions(nodes: &[Node], out: &mut Vec<(String, Pos)>) {
    for node in nodes {
        if let Some(pos) = node.pos() {
            out.push((node.type_name().to_string(), pos.clone()));
        }
        if let Some(children) = node.children() {
            positions(children, out);
        }
    }
}

fn all(document: &api::ast::Document) -> Vec<(String, Pos)> {
    let mut out = Vec::new();
    positions(&document.children, &mut out);
    out
}

fn pos(file: Option<&str>, start: u32, end: u32) -> String {
    let file = file.map_or_else(String::new, |f| format!(r#","file":"{f}""#));
    format!(
        r#"{{"startLine":1,"endLine":1,"startColumn":{},"endColumn":{},"startOffset":{start},"endOffset":{end}{file}}}"#,
        start + 1,
        end + 1
    )
}

#[test]
fn the_render_view_keeps_pos_file_of_a_decoded_tree() {
    let json = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","pos":{"startLine":1,"endLine":1,"startColumn":1,"endColumn":3,"startOffset":0,"endOffset":2,"file":"a.crv"},"children":[{"type":"text","value":"Hi"}]}]}"#;
    let tree = api::decode_tree(json, &api::TreeReadOptions::default()).expect("tree");
    let view = Carve::new()
        .render_view_tree(&tree, &RenderOptions::default())
        .expect("view");
    let pos = view.document().children[0].pos().expect("pos");
    assert_eq!(pos, tree.document().children[0].pos().expect("pos"));
    assert_eq!(pos.file.as_deref(), Some("a.crv"));
    assert_eq!((pos.start(), pos.end()), (0, 2));
}

#[test]
fn every_node_keeps_its_own_file_through_the_render_view() {
    let json = format!(
        r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","pos":{},"children":[{{"type":"text","value":"A ","pos":{}}},{{"type":"strong","pos":{},"children":[{{"type":"text","value":"b","pos":{}}}]}}]}},{{"type":"paragraph","pos":{},"children":[{{"type":"text","value":"C","pos":{}}}]}}]}}"#,
        pos(Some("a.crv"), 0, 5),
        pos(Some("a.crv"), 0, 2),
        pos(Some("b.crv"), 2, 5),
        pos(None, 3, 4),
        pos(Some("a.crv"), 7, 8),
        pos(Some("c.crv"), 7, 8),
    );
    let tree = api::decode_tree(&json, &api::TreeReadOptions::default()).expect("tree");
    let view = Carve::new()
        .render_view_tree(&tree, &RenderOptions::default())
        .expect("view");
    let got = all(view.document());
    assert_eq!(got, all(tree.document()));
    let files: Vec<_> = got.iter().map(|(_, p)| p.file.as_deref()).collect();
    assert_eq!(
        files,
        [
            Some("a.crv"),
            Some("a.crv"),
            Some("b.crv"),
            None,
            Some("a.crv"),
            Some("c.crv")
        ]
    );
}

#[test]
fn a_claimed_include_keeps_its_files_through_the_render_view() {
    let mut includes = Includes::new(Arc::new(|request: &Request<'_>| {
        ((request.path == "tabs.crv")
            .then(|| {
                let text = ":::: tabs\n::: tab \"One\"\nContent.\n:::\n::::\n";
                (text.as_bytes().to_vec(), request.path.to_string())
            })
            .ok_or(Cause::NotFound))
        .map(|(text, id)| carve::api::IncludeAnswer::new(text, id))
    }));
    includes.file = None;
    let mut options = RenderOptions::default();
    options.includes = Some(includes);
    let mut host = Carve::new();
    host.enable_standard(
        "carve.tabs".parse().expect("standard extension name"),
        carve::api::StandardOptions::new().with_renderer(true),
    )
    .expect("tabs");
    let tree = host
        .parse("Top.\n\n{{ tabs.crv }}\n", &options.parse_options())
        .expect("parse");
    let parsed = all(tree.document());
    assert!(
        parsed
            .iter()
            .any(|(_, p)| p.file.as_deref() == Some("tabs.crv")),
        "{parsed:?}"
    );
    let view = host
        .render_view_tree(&tree, &RenderOptions::default())
        .expect("view");
    assert_eq!(all(view.document()), parsed);
}
