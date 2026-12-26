//! carve#8852: a transform may keep the node it was given; the claim pass
//! does not claim that node again.

use carve::api::ast::{BlockExtension, InlineExtension, Node, Paragraph, Strong, Text};
use carve::api::extensions::{Bundle, Claim, Claimed, Form, Matcher};
use carve::api::{
    Carve, Extension, ExtensionDeclaration, ParseOptions, RenderOptions, StandardOptions,
    encode_tree,
};
use serde_json::Value;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

type Transform = Box<dyn Fn(&Claim<'_>) -> Vec<Node> + Send + Sync>;

/// A host that claims each `(extension, form, name)`, whose nodes hold the
/// children the transform gives. `json` runs the claims on the JSON tree.
fn host(claims: Vec<(&'static str, Form, &'static str, Transform)>, json: bool) -> Carve {
    let mut bundle = Bundle::default();
    for (extension, form, name, transform) in claims {
        bundle
            .extensions
            .push(Extension::new(ExtensionDeclaration::new(extension, "1")));
        let claimer = move |claim: &Claim<'_>| -> Option<Claimed> {
            let children = transform(claim);
            Some(if claim.form == Form::Inline {
                let mut ext = InlineExtension::default();
                ext.name = extension.into();
                ext.version = Some("1".into());
                ext.fallback = Some(Vec::new().into());
                ext.children = children.into();
                Claimed::Inline(ext)
            } else {
                let mut ext = BlockExtension::default();
                ext.name = extension.into();
                ext.version = "1".into();
                ext.fallback = vec![Node::Paragraph(Box::<Paragraph>::default())].into();
                ext.children = children.into();
                Claimed::Block(ext)
            })
        };
        bundle
            .matchers
            .push(Matcher::new(extension, form, name, claimer));
    }
    let mut host = Carve::new();
    host.register(bundle).unwrap();
    if json {
        host.enable_standard("carve.tabs".parse().unwrap(), StandardOptions::default())
            .unwrap();
    }
    host
}

fn keep() -> Transform {
    Box::new(|claim| vec![claim.node.clone()])
}

fn text(value: &str) -> Node {
    let mut text = Text::default();
    text.value = value.into();
    Node::Text(Box::new(text))
}

fn core(name: &str, children: Vec<Node>) -> Node {
    let mut ext = InlineExtension::default();
    ext.name = name.into();
    ext.children = children.into();
    Node::InlineExtension(Box::new(ext))
}

/// A node named `next` that holds one text more than the claimed one.
fn grow(next: &'static str) -> Transform {
    Box::new(move |claim| {
        let mut children = vec![text("q")];
        if let Node::InlineExtension(ext) = claim.node {
            children.extend(ext.children.iter().cloned());
        }
        vec![core(next, children)]
    })
}

/// The tree as `name(children)`, each text as its value.
fn shape(node: &Value) -> String {
    if node["type"] == "text" {
        return node["value"].as_str().unwrap().into();
    }
    let name = node.get("name").unwrap_or(&node["type"]).as_str().unwrap();
    let children: Vec<String> = node["children"]
        .as_array()
        .into_iter()
        .flatten()
        .map(shape)
        .collect();
    format!("{name}({})", children.join(" "))
}

/// The shape of the claimed tree and the failed transforms, which a render
/// reports too.
fn claimed(host: &Carve, source: &str) -> (String, Vec<String>) {
    let failures = |entries: &[carve::api::Entry]| -> Vec<String> {
        entries
            .iter()
            .filter(|entry| entry.code.as_str() == "extension-transform-failed")
            .map(|entry| entry.message.to_string())
            .collect()
    };
    let parsed = host
        .parse_with_diagnostics(source, &ParseOptions::default())
        .unwrap();
    let tree: Value = serde_json::from_str(&encode_tree(&parsed.tree)).unwrap();
    let shapes: Vec<String> = tree["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(shape)
        .collect();
    let failed = failures(&parsed.diagnostics);
    let rendered = host
        .render_with_diagnostics(source, &RenderOptions::default())
        .unwrap();
    assert_eq!(failures(&rendered.diagnostics), failed);
    (shapes.join(" "), failed)
}

fn failed(name: &str) -> String {
    format!(
        "The extension {name} transform failed: its result is claimed again without end; the core source node was retained"
    )
}

#[test]
fn a_kept_node_is_the_child() {
    for json in [false, true] {
        for (form, source, expected) in [
            (Form::Inline, "a :foo[b]\n", "paragraph(a  o.x(foo(b)))"),
            (Form::Leaf, "::foo[b]\n", "o.x(foo(b))"),
            (Form::Div, "::: foo\nb\n:::\n", "o.x(div(paragraph(b)))"),
            (Form::Fence, "```foo\nb\n```\n", "o.x(code_block())"),
            (
                Form::Inline,
                "a :foo[b :foo[c]]\n",
                "paragraph(a  o.x(foo(b  o.x(foo(c)))))",
            ),
            (
                Form::Div,
                ":::: foo\n::: foo\nb\n:::\n::::\n",
                "o.x(div(o.x(div(paragraph(b)))))",
            ),
        ] {
            let host = host(vec![("o.x", form, "foo", keep())], json);
            assert_eq!(claimed(&host, source), (expected.into(), vec![]));
        }
    }
}

#[test]
fn a_node_with_the_same_content_and_other_attributes_is_claimed() {
    let transform: Transform = Box::new(|claim| match claim.node {
        Node::InlineExtension(ext) if ext.attrs.is_some() => vec![core("foo", vec![text("b")])],
        _ => Vec::new(),
    });
    let host = host(vec![("o.x", Form::Inline, "foo", transform)], false);
    assert_eq!(
        claimed(&host, "a :foo[b]{.k}\n").0,
        "paragraph(a  o.x(o.x()))"
    );
}

#[test]
fn a_node_with_the_same_source_text_and_another_tree_is_claimed() {
    for json in [false, true] {
        let transform: Transform = Box::new(|claim| match claim.node {
            Node::InlineExtension(ext) => match ext.children.first() {
                Some(Node::Image(image)) if image.decorative != Some(true) => {
                    let mut image = image.clone();
                    image.alt = None;
                    image.decorative = Some(true);
                    vec![core("foo", vec![Node::Image(image)])]
                }
                _ => Vec::new(),
            },
            _ => Vec::new(),
        });
        let host = host(vec![("o.x", Form::Inline, "foo", transform)], json);
        assert_eq!(
            claimed(&host, "a :foo[![](x)]\n").0,
            "paragraph(a  o.x(o.x()))"
        );
    }
}

#[test]
fn a_copy_without_the_resolved_fields_stays_core() {
    for json in [false, true] {
        let transform: Transform = Box::new(|claim| {
            let mut node = claim.node.clone();
            if let Node::InlineExtension(ext) = &mut node {
                let mut children = ext.children.to_vec();
                if let Some(Node::Link(link)) = children.first_mut() {
                    link.href = None;
                }
                ext.children = children.into();
            }
            vec![node]
        });
        let host = host(vec![("o.x", Form::Inline, "foo", transform)], json);
        assert_eq!(
            claimed(&host, "a :foo[[x][r]]\n\n[r]: /u\n").0,
            "paragraph(a  o.x(foo(link(x)))) link_reference_definition()"
        );
    }
}

#[test]
fn a_fence_without_the_caption_of_the_claimed_one_is_claimed() {
    for json in [false, true] {
        let transform: Transform = Box::new(|claim| match claim.node {
            Node::CodeBlock(code) if code.caption.is_some() => {
                let mut code = code.clone();
                code.caption = None;
                vec![Node::CodeBlock(code)]
            }
            _ => Vec::new(),
        });
        let host = host(vec![("o.x", Form::Fence, "foo", transform)], json);
        assert_eq!(claimed(&host, "```foo\nb\n```\n^ c\n").0, "o.x(o.x())");
    }
}

/// `levels` nested marks around `node`.
fn nest(levels: usize, mut node: Node) -> Node {
    for _ in 0..levels {
        let mut strong = Strong::default();
        strong.children = vec![node].into();
        node = Node::Strong(Box::new(strong));
    }
    node
}

#[test]
fn a_result_deeper_than_a_reader_takes_is_refused() {
    for json in [false, true] {
        for levels in [300, 5_000, 100_000] {
            let transform: Transform = Box::new(move |_| vec![nest(levels, text("x"))]);
            let host = host(vec![("o.x", Form::Inline, "foo", transform)], json);
            let parsed = host
                .parse_with_diagnostics("a :foo[b]\n", &ParseOptions::default())
                .unwrap();
            let messages: Vec<_> = parsed.diagnostics.iter().map(|e| &*e.message).collect();
            assert_eq!(
                messages,
                ["Invalid transform of o.x; the core source node was retained"]
            );
            assert!(!encode_tree(&parsed.tree).contains("o.x"));
        }
    }
}

#[test]
fn results_in_results_that_nest_too_deep_fail() {
    for json in [false, true] {
        let deep: Transform = Box::new(|claim| {
            let body = format!("{}q", claim.source.body);
            vec![nest(150, core("foo", vec![text(&body)]))]
        });
        let host = host(vec![("o.x", Form::Inline, "foo", deep)], json);
        assert_eq!(
            claimed(&host, "a :foo[b]\n"),
            (
                "paragraph(a  foo(b))".into(),
                vec!["The extension o.x transform failed: its result is nested too deep; the core source node was retained".into()]
            )
        );
    }
}

#[test]
fn two_extensions_that_claim_each_other_end() {
    for json in [false, true] {
        let host = host(
            vec![
                (
                    "o.x",
                    Form::Inline,
                    "foo",
                    Box::new(|_| vec![core("bar", Vec::new())]),
                ),
                (
                    "o.y",
                    Form::Inline,
                    "bar",
                    Box::new(|_| vec![core("foo", vec![text("b")])]),
                ),
            ],
            json,
        );
        assert_eq!(
            claimed(&host, "a :foo[b]\n"),
            ("paragraph(a  o.x(o.y(foo(b))))".into(), vec![])
        );
    }
}

#[test]
fn a_transform_that_never_ends_keeps_the_core_node() {
    for json in [false, true] {
        let host = host(
            vec![
                ("o.x", Form::Inline, "foo", grow("bar")),
                ("o.y", Form::Inline, "bar", grow("foo")),
                ("o.k", Form::Inline, "keep", keep()),
            ],
            json,
        );
        assert_eq!(
            claimed(&host, "a :foo[b]\n\n:bar[c]\n"),
            (
                "paragraph(a  foo(b)) paragraph(bar(c))".into(),
                vec![failed("o.x"), failed("o.y")]
            )
        );
        assert_eq!(
            claimed(&host, "a :keep[:foo[b :keep[c]]]\n"),
            (
                "paragraph(a  o.k(keep(foo(b  o.k(keep(c))))))".into(),
                vec![failed("o.x")]
            )
        );
    }
}

#[test]
fn a_failed_claim_declares_no_extension() {
    for json in [false, true] {
        let claims = vec![("o.x", Form::Inline, "foo", grow("foo"))];
        let tree = host(claims, json).parse("a :foo[b]\n", &ParseOptions::default());
        assert!(!encode_tree(&tree.unwrap()).contains("o.x"));
    }
}

#[test]
fn a_chain_that_ends_is_claimed_up_to_the_nesting_limit() {
    let count: fn() -> Transform = || {
        Box::new(|claim| match claim.source.body.get(1..) {
            None | Some("") => Vec::new(),
            Some(rest) => vec![core("foo", vec![text(rest)])],
        })
    };
    let host = host(vec![("o.x", Form::Inline, "foo", count())], false);
    let (tree, _) = claimed(&host, &format!("a :foo[{}]\n", "b".repeat(32)));
    assert_eq!(
        tree,
        format!("paragraph(a  {}{})", "o.x(".repeat(32), ")".repeat(32))
    );
    let (tree, failures) = claimed(&host, &format!("a :foo[{}]\n", "b".repeat(33)));
    assert_eq!(tree, format!("paragraph(a  foo({}))", "b".repeat(33)));
    assert_eq!(failures, vec![failed("o.x")]);
}

#[test]
fn the_source_nodes_between_built_nodes_do_not_count() {
    let next: Transform = Box::new(|claim| match claim.node {
        Node::InlineExtension(ext) => vec![core("bar", ext.children.to_vec())],
        _ => Vec::new(),
    });
    let pass: Transform = Box::new(|claim| match claim.node {
        Node::InlineExtension(ext) => ext.children.to_vec(),
        _ => Vec::new(),
    });
    let host = host(
        vec![
            ("o.x", Form::Inline, "foo", next),
            ("o.y", Form::Inline, "bar", pass),
        ],
        false,
    );
    let source = format!("a {}b{}\n", ":foo[".repeat(20), "]".repeat(20));
    let tree = format!(
        "paragraph(a  {}b{})",
        "o.x(o.y(".repeat(20),
        "))".repeat(20)
    );
    assert_eq!(claimed(&host, &source), (tree, vec![]));
}

#[test]
fn a_built_node_with_the_position_of_a_source_node_counts() {
    for json in [false, true] {
        let calls = AtomicUsize::new(0);
        let build: Transform = Box::new(move |claim| {
            let Node::InlineExtension(ext) = claim.node else {
                return Vec::new();
            };
            let mut made = match ext.children.first() {
                Some(Node::InlineExtension(first)) => first.clone(),
                _ => ext.clone(),
            };
            let call = calls.fetch_add(1, Ordering::Relaxed);
            made.children = vec![text(&format!("q{call}"))].into();
            vec![Node::InlineExtension(made)]
        });
        let host = host(vec![("o.x", Form::Inline, "foo", build)], json);
        assert_eq!(
            claimed(&host, "a :foo[:foo[b]]\n"),
            (
                "paragraph(a  foo(foo(b)))".into(),
                vec![failed("o.x"), failed("o.x")]
            )
        );
    }
}

#[test]
fn claimed_nodes_nested_in_built_ones_end_at_the_depth_of_a_reader() {
    for json in [false, true] {
        let wrap: Transform = Box::new(|claim| vec![core("foo", vec![claim.node.clone()])]);
        let host = host(vec![("o.x", Form::Inline, "foo", wrap)], json);
        let parsed = host
            .parse_with_diagnostics("a :foo[b]\n", &ParseOptions::default())
            .unwrap();
        let messages: Vec<_> = parsed.diagnostics.iter().map(|e| &*e.message).collect();
        assert_eq!(
            messages,
            ["Invalid transform of o.x; the core source node was retained"]
        );
    }
}

#[test]
fn nested_endless_claims_call_their_transforms_a_bounded_number_of_times() {
    for json in [false, true] {
        // The counts of carve-js.
        for (depth, expected) in [(1, 33), (2, 99)] {
            let calls = Arc::new(AtomicUsize::new(0));
            let count = Arc::clone(&calls);
            let endless: Transform = Box::new(move |claim| {
                count.fetch_add(1, Ordering::Relaxed);
                let Node::InlineExtension(ext) = claim.node else {
                    return Vec::new();
                };
                let mut inner = vec![text("q ")];
                inner.extend(ext.children.iter().cloned());
                let mut children = ext.children.to_vec();
                children.push(core("foo", inner));
                children
            });
            let host = host(vec![("o.x", Form::Inline, "foo", endless)], json);
            let source = format!("a {}b{}\n", ":foo[".repeat(depth), "]".repeat(depth));
            let tree = host
                .parse(source.as_str(), &ParseOptions::default())
                .unwrap();
            assert!(!encode_tree(&tree).contains("o.x"));
            assert_eq!(calls.load(Ordering::Relaxed), expected);
        }
    }
}

#[test]
fn a_nest_of_the_source_is_claimed_below_the_limit() {
    for json in [false, true] {
        let mut source = "b".to_string();
        for level in 0..70 {
            let run = ":".repeat(3 + level);
            source = format!("{run} foo\n{source}\n{run}");
        }
        let host = host(vec![("o.x", Form::Div, "foo", keep())], json);
        // The JSON nests deeper than `serde_json` reads.
        let parsed = host
            .parse_with_diagnostics(source.as_str(), &ParseOptions::default())
            .unwrap();
        assert!(parsed.diagnostics.is_empty());
        let tree = encode_tree(&parsed.tree);
        assert_eq!(tree.matches("\"block_extension\"").count(), 70);
    }
}
