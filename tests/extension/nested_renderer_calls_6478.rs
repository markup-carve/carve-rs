//! C2-X-092: at most 256 renderer calls run inside each other. The node of a deeper call writes its
//! fallback, and a node that reached the limit is not called again inside its own call.

use carve::api::ast::{BlockExtension, BlockQuote, Node, Paragraph, Strong, Text};
use carve::api::{
    Carve, Channel, Element, Entry, Error, Extension, ExtensionDeclaration, Output, RenderContext,
    RenderOptions, Renderer, TreeReadOptions, decode_tree, extensions,
};
use serde_json::{Value, json};
use std::slice::from_ref;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

const LIMIT: usize = 256;

type Render = Box<dyn Fn(&Node, &RenderContext<'_>, usize) -> Output + Send + Sync>;

/// Counts its calls and gives the number of each to `render`.
struct Counted {
    calls: Arc<AtomicUsize>,
    render: Render,
}

impl Renderer for Counted {
    fn render(&self, node: &Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
        let call = self.calls.fetch_add(1, Relaxed) + 1;
        // Ends a render that the limit does not.
        if call > 5000 {
            return Ok(Output::text("endless"));
        }
        Ok((self.render)(node, cx, call))
    }
}

struct Rendered {
    html: String,
    calls: usize,
    /// The diagnostics as `code path`.
    losses: Vec<String>,
}

impl Rendered {
    fn count(&self, part: &str) -> usize {
        self.html.matches(part).count()
    }
}

fn rendered(children: &Value, renderers: Vec<(&str, Render)>) -> Rendered {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut host = Carve::new();
    let mut declared = Vec::new();
    for (name, render) in renderers {
        declared.push(json!({"name": name, "version": "1", "required": false, "slots": []}));
        let calls = Arc::clone(&calls);
        let extension = Extension::new(ExtensionDeclaration::new(name, "1"))
            .with_renderer(Channel::Interactive, Counted { calls, render });
        host.register_extension(extension).unwrap();
    }
    let document = json!({"type": "document", "astVersion": "3.0", "extensions": declared, "children": children});
    let tree = decode_tree(&document.to_string(), &TreeReadOptions::default()).unwrap();
    let out = host
        .render_tree_with_diagnostics(&tree, &options())
        .unwrap();
    Rendered {
        html: out.html,
        calls: calls.load(Relaxed),
        losses: losses(&out.diagnostics),
    }
}

fn options() -> RenderOptions {
    let mut options = RenderOptions::default();
    options.max_losses = 10_000;
    options
}

fn losses(diagnostics: &[Entry]) -> Vec<String> {
    let entries = diagnostics.iter();
    entries
        .map(|entry| format!("{} {}", entry.code, entry.path.as_deref().unwrap_or("-")))
        .collect()
}

fn note_json(children: &Value) -> Value {
    json!({"type": "block_extension", "name": "ex.note", "version": "1", "children": children,
        "fallback": [{"type": "paragraph", "children": [{"type": "text", "value": "f"}]}]})
}

fn text(value: &str) -> Node {
    let mut text = Text::default();
    text.value = value.into();
    Node::Text(Box::new(text))
}

/// A node of its own, with the fallback `f`.
fn note(name: &str, children: Vec<Node>) -> Node {
    let mut paragraph = Paragraph::default();
    paragraph.children = vec![text("f")].into();
    let mut ext = BlockExtension::default();
    ext.name = name.into();
    ext.version = "1".into();
    ext.fallback = vec![Node::Paragraph(Box::new(paragraph))].into();
    ext.children = children.into();
    Node::BlockExtension(Box::new(ext))
}

fn quote(child: Node) -> Node {
    let mut quote = BlockQuote::default();
    quote.children = vec![child].into();
    Node::BlockQuote(Box::new(quote))
}

fn children(node: &Node) -> &[Node] {
    match node {
        Node::BlockExtension(ext) => &ext.children,
        _ => &[],
    }
}

/// The render of one `ex.note` and its renderer.
fn one(
    render: impl Fn(&Node, &RenderContext<'_>, usize) -> Output + Send + Sync + 'static,
) -> Rendered {
    rendered(
        &json!([note_json(&json!([]))]),
        vec![("ex.note", Box::new(render))],
    )
}

#[test]
fn a_renderer_that_returns_its_node_ends_at_the_limit() {
    let bare = one(|node, cx, _| cx.blocks(from_ref(node)));
    assert_eq!((bare.calls, bare.count("<p>f</p>")), (LIMIT, 1));
    assert_eq!(bare.losses, ["extension-renderer-failed /children/0"]);

    let quoted = one(|node, cx, _| cx.blocks(&[quote(node.clone())][..]));
    assert_eq!((quoted.calls, quoted.count("<p>f</p>")), (LIMIT, 1));
    assert_eq!(quoted.count("<blockquote>"), LIMIT);
    assert_eq!(quoted.losses, bare.losses);
}

#[test]
fn inline_content_ends_at_the_limit() {
    let source = json!([{"type": "paragraph", "children": [{"type": "inline_extension",
        "name": "ex.mark", "version": "1", "children": [], "fallback": [{"type": "text", "value": "f"}]}]}]);
    let render: Render = Box::new(|node, cx, _| {
        let mut strong = Strong::default();
        strong.children = vec![node.clone()].into();
        cx.inlines(&[Node::Strong(Box::new(strong))][..])
    });
    let out = rendered(&source, vec![("ex.mark", render)]);
    let (open, close) = ("<strong>".repeat(LIMIT), "</strong>".repeat(LIMIT));
    assert_eq!(out.calls, LIMIT);
    assert_eq!(out.html.trim_end(), format!("<p>{open}f{close}</p>"));
    assert_eq!(out.losses.len(), 1, "{:?}", out.losses);
}

#[test]
fn the_calls_of_two_renderers_count_together() {
    let to = |name: &'static str| -> Render {
        Box::new(move |_, cx, _| cx.blocks(&[quote(note(name, Vec::new()))][..]))
    };
    let source = json!([note_json(&json!([]))]);
    let out = rendered(
        &source,
        vec![("ex.note", to("ex.b")), ("ex.b", to("ex.note"))],
    );
    assert_eq!((out.calls, out.count("<blockquote>")), (LIMIT, LIMIT));
    assert_eq!((out.count("<p>f</p>"), out.losses.len()), (1, 1));
}

/// Without the rule for a node that reached the limit, the calls double at every level.
#[test]
fn a_node_returned_several_times_is_called_256_times() {
    for (times, fallbacks) in [(2, 257), (3, 513)] {
        let out = one(move |node, cx, _| cx.blocks(&vec![node.clone(); times][..]));
        assert_eq!((out.calls, out.count("<p>f</p>")), (LIMIT, fallbacks));
        assert_eq!(out.losses.len(), fallbacks);
        let failed = "extension-renderer-failed /children/0";
        assert!(out.losses.iter().all(|loss| loss == failed));
    }
}

/// Two nodes that lead to each other: each is refused inside its own call once it reached the limit.
#[test]
fn a_node_the_host_keeps_stays_the_same_node() {
    let kept = Arc::new(Mutex::new(None));
    let first = Arc::clone(&kept);
    let b = note("ex.b", Vec::new());
    let to_b: Render = Box::new(move |node, cx, _| {
        first.lock().unwrap().get_or_insert_with(|| node.clone());
        cx.blocks(&[b.clone(), b.clone()][..])
    });
    let to_a: Render =
        Box::new(move |_, cx, _| cx.blocks(from_ref(kept.lock().unwrap().as_ref().unwrap())));
    let source = json!([note_json(&json!([]))]);
    let out = rendered(&source, vec![("ex.note", to_b), ("ex.b", to_a)]);
    assert_eq!(out.count("endless"), 0);
    assert!(out.calls < 2 * LIMIT, "{} calls", out.calls);
}

/// A tree of new nodes, each call one level deeper, up to `levels` calls.
fn grown(levels: usize) -> Rendered {
    one(move |_, cx, call| {
        if call == levels {
            Output::text("end")
        } else {
            cx.blocks(&[quote(note("ex.note", Vec::new()))][..])
        }
    })
}

#[test]
fn the_limit_is_256_calls() {
    for levels in [LIMIT - 1, LIMIT] {
        let within = grown(levels);
        assert_eq!((within.calls, within.count("end")), (levels, 1));
        assert!(within.losses.is_empty(), "{:?}", within.losses);
    }
    let over = grown(LIMIT + 1);
    assert_eq!(
        (over.calls, over.count("end"), over.count("<p>f</p>")),
        (LIMIT, 0, 1)
    );
    assert_eq!(over.losses.len(), 1, "{:?}", over.losses);
}

#[test]
fn siblings_do_not_nest() {
    let many = json!(vec![note_json(&json!([])); 1000]);
    let leaf = |_: &Node, _: &RenderContext<'_>, _: usize| Output::text("x");
    let out = rendered(&many, vec![("ex.note", Box::new(leaf))]);
    assert_eq!((out.calls, out.losses.len()), (1000, 0));

    let all = json!([{"type": "block_extension", "name": "ex.all", "version": "1", "children": many, "fallback": []}]);
    let own: Render = Box::new(|node, cx, _| cx.blocks(children(node)));
    let out = rendered(&all, vec![("ex.all", own), ("ex.note", Box::new(leaf))]);
    assert_eq!((out.calls, out.losses.len()), (1001, 0));
}

#[test]
fn the_next_node_of_the_document_starts_again() {
    let notes = json!([note_json(&json!([])), note_json(&json!([]))]);
    let own: Render = Box::new(|node, cx, _| cx.blocks(from_ref(node)));
    let out = rendered(&notes, vec![("ex.note", own)]);
    assert_eq!(out.calls, 2 * LIMIT);
    assert_eq!(
        out.losses,
        [
            "extension-renderer-failed /children/0",
            "extension-renderer-failed /children/1"
        ]
    );
}

/// Outside its own call, a node that reached the limit is called again, but not inside that call.
#[test]
fn a_node_that_reached_the_limit_is_called_again_beside_its_call() {
    let pair: Render = Box::new(|node, cx, _| {
        let child = &children(node)[0];
        cx.blocks(&[child.clone(), child.clone()][..])
    });
    let own: Render = Box::new(|node, cx, _| cx.blocks(from_ref(node)));
    let source = json!([{"type": "block_extension", "name": "ex.pair", "version": "1",
        "children": [note_json(&json!([]))], "fallback": []}]);
    let out = rendered(&source, vec![("ex.pair", pair), ("ex.note", own)]);
    assert_eq!((out.calls, out.count("<p>f</p>")), (1 + (LIMIT - 1) + 1, 2));
}

/// The stack of a thread that Rust starts, also in a debug build.
fn on_a_small_stack(run: impl FnOnce() + Send + 'static) {
    let thread = std::thread::Builder::new().stack_size(2 << 20).spawn(run);
    thread.unwrap().join().unwrap();
}

#[test]
fn deep_content_in_each_call_keeps_a_small_stack() {
    on_a_small_stack(|| {
        let out = one(|node, cx, _| {
            let nested = (0..30).fold(node.clone(), |inner, _| quote(inner));
            cx.blocks(from_ref(&nested))
        });
        assert_eq!((out.calls, out.count("<blockquote>")), (LIMIT, 30 * LIMIT));
        assert_eq!(out.losses.len(), 1, "{:?}", out.losses);
    });
}

/// C2-X-084 admits 256 levels of output in each call. The callbacks stay on the thread of the caller.
#[test]
fn deep_output_in_each_call_keeps_a_small_stack() {
    on_a_small_stack(|| {
        let here = std::thread::current().id();
        let out = one(move |node, cx, _| {
            assert_eq!(std::thread::current().id(), here);
            let id = cx.next_id("n");
            let content = cx.blocks(from_ref(node));
            let inner = Element::new("b")
                .with_attribute("id", id)
                .with_child(content);
            (0..250)
                .fold(inner, |inner, _| Element::new("div").with_child(inner))
                .into()
        });
        assert_eq!((out.calls, out.count("<div>")), (LIMIT, 250 * LIMIT));
        for n in 1..=LIMIT {
            assert_eq!(out.count(&format!("id=\"n-{n}\"")), 1, "{n}");
        }
    });
}

#[test]
fn a_loss_has_a_path_where_the_node_is_the_returned_one() {
    let changed = one(|node, cx, _| {
        let mut node = node.clone();
        if let Node::BlockExtension(ext) = &mut node {
            ext.lang = Some("fr".into());
        }
        cx.blocks(from_ref(&node))
    });
    assert_eq!(
        (changed.calls, changed.losses),
        (
            LIMIT,
            vec!["extension-renderer-failed /children/0".to_string()]
        )
    );
    let fresh = one(|_, cx, _| cx.blocks(from_ref(&note("ex.note", Vec::new()))));
    assert_eq!(
        (fresh.calls, fresh.losses),
        (LIMIT, vec!["extension-renderer-failed -".to_string()])
    );
}

/// Content changes its thread at some level; what the render knows goes along.
#[test]
fn content_is_the_same_at_every_level() {
    let wrapped = |levels: usize, inner: &Value| {
        let source = (0..levels).fold(inner.clone(), |inner, _| json!([note_json(&inner)]));
        let own = || -> Render { Box::new(|node, cx, _| cx.blocks(children(node))) };
        let out = rendered(&source, vec![("ex.note", own()), ("ex.box", own())]);
        assert_eq!(out.losses, Vec::<String>::new());
        out.html
    };
    let text = |value: &str| json!([{"type": "text", "value": value}]);
    let heading =
        json!([{"type": "heading", "level": 2, "attrs": {"id": "h"}, "children": text("Head")}]);
    let admonition =
        json!([{"type": "admonition", "kind": "note", "title": text("T"), "children": []}]);
    let in_box = |children: &Value| json!({"type": "block_extension", "name": "ex.box", "version": "1", "children": children, "fallback": []});
    let reference = json!({"type": "paragraph", "children": [{"type": "xref", "key": "h", "namespace": "heading"}]});
    let inner = json!([reference, in_box(&heading), in_box(&admonition)]);
    let flat = wrapped(1, &inner);
    assert!(flat.contains("<a href=\"#h\">Head</a>"), "{flat}");
    assert!(flat.contains("aria-labelledby"), "{flat}");
    for levels in 2..=20 {
        assert_eq!(wrapped(levels, &inner), flat, "{levels}");
    }
}

/// Nodes of their own at the limit: each is refused once.
#[test]
fn a_wide_content_at_the_limit_is_refused_node_by_node() {
    let out = one(|_, cx, call| {
        let width = if call == LIMIT { 3000 } else { 1 };
        let nodes: Vec<Node> = (0..width).map(|_| note("ex.note", Vec::new())).collect();
        cx.blocks(&nodes[..])
    });
    assert_eq!(
        (out.calls, out.count("<p>f</p>"), out.losses.len()),
        (LIMIT, 3000, 3000)
    );
}

/// The renderer of a captioned fence gets a node without the caption, which is the same node.
#[test]
fn a_captioned_fence_ends_at_the_limit() {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut bundle = extensions::mermaid(extensions::PresetOptions::default()).without_renderers();
    bundle.extensions = bundle
        .extensions
        .into_iter()
        .map(|extension| {
            let calls = Arc::clone(&calls);
            let render: Render =
                Box::new(|node, cx, _| cx.blocks(&[node.clone(), node.clone()][..]));
            extension.with_renderer(Channel::Interactive, Counted { calls, render })
        })
        .collect();
    let mut host = Carve::new();
    host.register(bundle).unwrap();
    let out = host
        .render_with_diagnostics("```mermaid\na\n```\n^ c\n", &options())
        .unwrap();
    assert_eq!(calls.load(Relaxed), LIMIT);
    assert_eq!(out.html.matches("<figcaption>").count(), 1, "{}", out.html);
    assert_eq!(losses(&out.diagnostics).len(), LIMIT + 1);
}
