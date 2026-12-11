//! carve-rs#5500: the claim API is typed, and a source name resolves in the file its div came from.

use carve::api::ast::{BlockExtension, Node, Paragraph, Text};
use carve::api::extensions::{Bundle, Claim, Claimed, Form, Matcher};
use carve::api::{Carve, Extension, ExtensionDeclaration, RenderOptions};
use std::sync::{Arc, Mutex};

fn paragraph(text: &str) -> Node {
    let mut leaf = Text::default();
    leaf.value = text.into();
    let mut para = Paragraph::default();
    para.children = vec![Node::Text(Box::new(leaf))].into();
    Node::Paragraph(Box::new(para))
}

/// The source names of the divs and fences in a body, through expanded includes.
fn names(claim: &Claim<'_>, nodes: &[Node], out: &mut Vec<String>) {
    for node in nodes {
        if let Some(name) = claim.source_name(node) {
            out.push(name);
        }
        node.for_each_child(&mut |child| names(claim, std::slice::from_ref(child), out));
    }
}

fn host(seen: Arc<Mutex<Vec<String>>>) -> Carve {
    let claimer = move |claim: &Claim<'_>| -> Option<Claimed> {
        let Node::Div(div) = claim.node else {
            return None;
        };
        let mut found = Vec::new();
        names(claim, div.children.as_slice(), &mut found);
        let line = format!(
            "{} file={} names={} body={:?}",
            claim.source.name,
            claim.file.unwrap_or("-"),
            found.join(","),
            claim.source.body,
        );
        seen.lock().unwrap().push(line.clone());
        let mut ext = BlockExtension::default();
        ext.name = "test.box".into();
        ext.version = "1".into();
        ext.fallback = vec![paragraph(&format!("box {}", found.join(",")))].into();
        Some(Claimed::Block(ext))
    };
    let mut bundle = Bundle::default();
    bundle.extensions = vec![Extension::new({
        let mut value = ExtensionDeclaration::new("", "");
        value.name = "test.box".into();
        value.version = "1".into();
        value
    })];
    bundle.matchers = vec![Matcher::new(
        "test.box",
        Form::Div,
        "box",
        Box::new(claimer),
    )];
    let mut host = Carve::new();
    host.register(bundle).unwrap();
    host
}

fn options() -> RenderOptions {
    let resolver = Arc::new(|request: &carve::include::Request<'_>| {
        let text = match request.path {
            "inner.crv" => "Lead.\n\n::: inner\nIn.\n:::\n\n``` js\nx\n```\n",
            "box.crv" => "Before.\n\n::: box\n::: kept\nK.\n:::\n:::\n",
            _ => return Err(carve::include::Cause::NotFound),
        };
        (Ok((text.as_bytes().to_vec(), request.path.to_string())))
            .map(|(text, id)| carve::api::IncludeAnswer::new(text, id))
    });
    let mut value = RenderOptions::default();
    value.includes = Some(carve::include::Includes::new(resolver));
    value
}

#[test]
fn a_div_from_an_included_file_in_the_body_is_named_in_its_own_file() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let host = host(Arc::clone(&seen));
    let html = host
        .render(
            "::: box\n::: top\nT.\n:::\n\n{{ inner.crv }}\n:::\n",
            &options(),
        )
        .unwrap();
    assert_eq!(html, "<p>box top,inner,js</p>");
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert!(
        seen[0].starts_with("box file=- names=top,inner,js body="),
        "{seen:?}"
    );
}

#[test]
fn a_claimed_div_of_an_included_file_carries_that_file() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let host = host(Arc::clone(&seen));
    let html = host.render("{{ box.crv }}\n", &options()).unwrap();
    assert_eq!(html, "<p>Before.</p>\n<p>box kept</p>");
    let seen = seen.lock().unwrap();
    assert_eq!(
        *seen,
        vec!["box file=box.crv names=kept body=\"::: kept\\nK.\\n:::\\n\"".to_string()]
    );
}

#[test]
fn a_claim_without_includes_reads_the_top_file() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let host = host(Arc::clone(&seen));
    let html = host
        .render("::: box\n::: a\nA.\n:::\n:::\n", &RenderOptions::default())
        .unwrap();
    assert_eq!(html, "<p>box a</p>");
    assert_eq!(seen.lock().unwrap().len(), 1);
}
