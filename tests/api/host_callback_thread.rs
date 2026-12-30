//! Host callbacks run on the thread that called the engine, also where a snippet needs a deeper stack (carve-rb hands
//! Ruby procs in, which run on no other thread).

use carve::api::ast::{InlineExtension, Node, Text};
use carve::api::extensions::{
    self, Bundle, Claim, Claimed, CodeGroupOptions, DiagramBuilder, FencedRenderOptions, Form,
    Highlighter, Matcher, MathBlockOptions, MathBuilder, TableChartOptions, UrlGenerator,
    WikilinksOptions,
};
use carve::api::{
    self, Carve, Channel, DocumentTransform, Error, Extension, ExtensionDeclaration, IncludeAnswer,
    Includes, Mode, Output, ParseOptions, RenderContext, RenderOptions, Renderer, Tree,
    TreeReadOptions,
};
use carve::options::{CodeBlockRenderer, SocialResolver, SocialResolvers};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind, panic_any};
use std::sync::{Arc, Mutex};
use std::thread::{self, ThreadId};

/// The callbacks that ran, each with its thread.
#[derive(Clone, Default)]
struct Calls(Arc<Mutex<Vec<(&'static str, ThreadId)>>>);

impl Calls {
    fn add(&self, name: &'static str) {
        self.0.lock().unwrap().push((name, thread::current().id()));
    }

    /// The names since the last call of this, all of which ran on this thread.
    fn take(&self) -> BTreeSet<&'static str> {
        let calls = std::mem::take(&mut *self.0.lock().unwrap());
        let here = thread::current().id();
        let away: Vec<_> = calls.iter().filter(|(_, id)| *id != here).collect();
        assert!(away.is_empty(), "on another thread: {away:?}");
        calls.into_iter().map(|(name, _)| name).collect()
    }
}

struct Transform<F>(F);

impl<F: Fn(Tree) -> Result<Tree, Error> + Send + Sync> DocumentTransform for Transform<F> {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        (self.0)(view)
    }
}

struct Render<F>(F);

impl<F> Renderer for Render<F>
where
    F: Fn(&Node, &RenderContext<'_>) -> Result<Output, Error> + Send + Sync,
{
    fn render(&self, node: &Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
        (self.0)(node, cx)
    }
}

fn extension(name: &str) -> Extension {
    Extension::new(ExtensionDeclaration::new(name, "1"))
}

fn transforming(run: impl Fn(Tree) -> Result<Tree, Error> + Send + Sync + 'static) -> Carve {
    let mut host = Carve::new();
    host.register_extension(extension("test.transform").with_transform(Transform(run)))
        .unwrap();
    host
}

/// Claims `:hook[..]` with its content as children, which `render` receives.
fn hook(
    render: impl Fn(&Node, &RenderContext<'_>) -> Result<Output, Error> + Clone + Send + Sync + 'static,
    seen: impl Fn() + Send + Sync + 'static,
) -> Bundle {
    let claimer = move |claim: &Claim<'_>| -> Option<Claimed> {
        seen();
        let mut ext = InlineExtension::default();
        ext.name = "test.hook".into();
        ext.version = Some("1".into());
        ext.fallback = Some(Vec::new().into());
        ext.children = claim.node.children()?.to_vec().into();
        Some(Claimed::Inline(ext))
    };
    let mut bundle = Bundle::default();
    bundle.extensions = vec![
        extension("test.hook")
            .with_renderer(Channel::Interactive, Render(render.clone()))
            .with_renderer(Channel::BuildTime, Render(render)),
    ];
    bundle.matchers = vec![Matcher::new("test.hook", Form::Inline, "hook", claimer)];
    bundle
}

const SOURCE: &str = "{$v}: \"x\"

{{ part.crv }}

Use {{ $v }} :hook[a *b*] :hook[\"c\"] :wiki[Page] @ann #tag.

```rust
code
```

```dot
graph
```

```math
x^2
```

::: code-group
```js [A]
js
```
:::

{chart=bar}
|= a |= b |
| x | 1 |
";

/// Every callback a render can reach, each noted in `calls`.
fn every_hook(calls: &Calls) -> Result<(Carve, RenderOptions), Error> {
    let note = |name| {
        let calls = calls.clone();
        move || calls.add(name)
    };
    let mut host = Carve::new();
    let seen = note("transform");
    host.register_extension(
        extension("test.transform").with_transform(Transform(move |view| {
            seen();
            Ok(view)
        })),
    )?;
    let seen = note("renderer");
    let render = move |node: &Node, cx: &RenderContext<'_>| {
        seen();
        let children = node.children().unwrap();
        let text = cx.next_id("n") + "=" + &cx.plain_text(children) + ":";
        Ok(Output::Fragment(vec![
            Output::text(text),
            cx.inlines(children),
        ]))
    };
    host.register(hook(render, note("claimer")))?;
    let mut wiki = WikilinksOptions::default();
    let seen = note("url");
    wiki.url_generator = Some(UrlGenerator::new(move |r| {
        seen();
        Some(format!("/w/{}", r.page))
    }));
    host.register(extensions::wikilinks(wiki))?;
    let builder = |name| {
        let seen = note(name);
        DiagramBuilder::new(move |r| {
            seen();
            Ok(format!("<svg>{}</svg>", r.source.len()))
        })
    };
    let mut fenced = FencedRenderOptions::default();
    fenced.language = vec!["dot".into()];
    fenced.build = Some(builder("diagram"));
    host.register(extensions::fenced_render(fenced)?)?;
    let mut chart = TableChartOptions::default();
    chart.build = Some(builder("chart"));
    host.register(extensions::table_chart(chart))?;
    let mut math = MathBlockOptions::default();
    let seen = note("math");
    math.build = Some(MathBuilder::new(move |r| {
        seen();
        Ok(format!("<math>{}{}</math>", r.tex, r.display))
    }));
    host.register(extensions::math_block(math))?;
    let mut group = CodeGroupOptions::default();
    let seen = note("highlighter");
    group.highlighter = Some(Highlighter::new(move |r| {
        seen();
        Some(format!("<i>{}{:?}</i>", r.code, r.language))
    }));
    host.register(extensions::code_group(group))?;

    let mut opts = RenderOptions::default();
    opts.mode = Mode::Static;
    let seen = note("code block");
    opts.code_block_renderer = Some(CodeBlockRenderer::new(move |r| {
        seen();
        Some(format!("<b>{}{}</b>", r.node.value, r.default_html))
    }));
    let resolver = |name| {
        let seen = note(name);
        SocialResolver::new(move |r| {
            seen();
            Some(format!("/{}/{}{:?}", r.kind.as_str(), r.name, r.context))
        })
    };
    let mut social = SocialResolvers::default();
    social.resolve_mention = Some(resolver("mention"));
    social.resolve_tag = Some(resolver("tag"));
    social.context = Some("c".into());
    opts.social_resolvers = Some(social);
    let seen = note("include");
    opts.includes = Some(Includes::new(Arc::new(move |r| {
        seen();
        Ok(IncludeAnswer::new("Included.\n", r.path))
    })));
    Ok((host, opts))
}

const ON_TREE: [&str; 10] = [
    "chart",
    "code block",
    "diagram",
    "highlighter",
    "math",
    "mention",
    "renderer",
    "tag",
    "transform",
    "url",
];

#[test]
fn every_hook_of_a_render_runs_on_the_thread_of_its_caller() -> Result<(), Error> {
    let calls = Calls::default();
    let (host, opts) = every_hook(&calls)?;
    let html = host.render(SOURCE, &opts)?;
    let mut all = BTreeSet::from(ON_TREE);
    all.extend(["claimer", "include"]);
    assert_eq!(calls.take(), all);
    // Without a definition nothing leaves the thread, and the output is the same.
    let plain = SOURCE
        .replace("{$v}: \"x\"\n\n", "")
        .replace("{{ $v }}", "\"x\"");
    assert_eq!(html, host.render(plain.as_str(), &opts)?);
    assert_eq!(calls.take(), all);
    for part in [
        "n-1=a b:a <strong>b</strong>",
        "n-2=“c”:“c”",
        "/w/Page",
        "/mention/ann",
    ] {
        assert!(html.contains(part), "{part}: {html}");
    }

    assert_eq!(host.render_with_diagnostics(SOURCE, &opts)?.html, html);
    assert_eq!(calls.take(), all);
    let mut parse = ParseOptions::default();
    parse.includes = opts.includes.clone();
    let tree = host.parse(SOURCE, &parse)?;
    calls.take();
    assert_eq!(host.render_tree(&tree, &opts)?, html);
    assert_eq!(calls.take(), BTreeSet::from(ON_TREE));
    assert_eq!(host.render_tree_with_diagnostics(&tree, &opts)?.html, html);
    assert_eq!(calls.take(), BTreeSet::from(ON_TREE));
    Ok(())
}

#[test]
fn every_hook_of_a_diff_runs_on_the_thread_of_its_caller() -> Result<(), Error> {
    let calls = Calls::default();
    let (host, opts) = every_hook(&calls)?;
    let mut parse = ParseOptions::default();
    parse.includes = opts.includes.clone();
    let before = host.parse(SOURCE, &parse)?;
    let after = host.parse(SOURCE.replace("Use", "See").as_str(), &parse)?;
    calls.take();
    let html = host.render_diff(&before, &after, &opts)?;
    assert!(
        html.contains("<ins class=\"carve-diff\">See</ins>"),
        "{html}"
    );
    assert_eq!(calls.take(), BTreeSet::from(ON_TREE));
    Ok(())
}

#[test]
fn the_resolver_of_a_view_runs_on_the_thread_of_its_caller() -> Result<(), Error> {
    let calls = Calls::default();
    let (_, opts) = every_hook(&calls)?;
    let request = serde_json::json!({"call": "renderView", "source": SOURCE}).to_string();
    let reply = api::json::call_with_includes(&request, opts.includes.clone().unwrap());
    assert!(reply.starts_with("{\"ok\":{\"tree\":{"), "{reply}");
    assert!(reply.contains("Included."), "{reply}");
    assert_eq!(calls.take(), BTreeSet::from(["include"]));
    Carve::new().render_view(SOURCE, &opts)?;
    assert_eq!(calls.take(), BTreeSet::from(["include"]));
    Ok(())
}

#[test]
fn a_hook_can_call_the_engine() -> Result<(), Error> {
    const INNER: &str = "{$w}: *in*\n\n{{ $w }}\n";
    let calls = Calls::default();
    let inner = {
        let calls = calls.clone();
        transforming(move |view| {
            calls.add("inner");
            Ok(view)
        })
    };
    let render = {
        let calls = calls.clone();
        let inner = inner.clone();
        move |_: &Node, _: &RenderContext<'_>| {
            calls.add("renderer");
            let tree = inner.parse(INNER, &ParseOptions::default())?;
            let html = inner.render_tree(&tree, &RenderOptions::default())?;
            Ok(Output::text(html))
        }
    };
    let seen = calls.clone();
    let mut host = transforming(move |view| {
        seen.add("outer");
        let html = inner.render(INNER, &RenderOptions::default())?;
        assert_eq!(html, "<p><strong>in</strong></p>");
        Ok(view)
    });
    host.register(hook(render, || ()))?;
    let html = host.render("{$v}: x\n\n{{ $v }} :hook[a]\n", &RenderOptions::default())?;
    assert_eq!(
        html,
        "<p>x &lt;p&gt;&lt;strong&gt;in&lt;/strong&gt;&lt;/p&gt;</p>"
    );
    assert_eq!(calls.take(), BTreeSet::from(["inner", "outer", "renderer"]));
    Ok(())
}

#[test]
fn a_panic_in_a_hook_reaches_the_caller() -> Result<(), Error> {
    const SOURCE: &str = "{$v}: x\n\n{{ $v }} :hook[a] @ann\n";
    let opts = RenderOptions::default();
    let thrown = |host: &Carve| {
        let panic = catch_unwind(AssertUnwindSafe(|| host.render(SOURCE, &opts))).unwrap_err();
        panic.downcast_ref::<u8>().copied()
    };
    assert_eq!(thrown(&transforming(|_| panic_any(7_u8))), Some(7));
    let mut host = transforming(Ok);
    host.register(hook(|_, _| panic_any(8_u8), || ()))?;
    assert_eq!(thrown(&host), Some(8));
    // C2-H-126: a resolver that panics gives no URL.
    let mut opts = opts.clone();
    let mut social = SocialResolvers::default();
    social.resolve_mention = Some(SocialResolver::new(|_| panic_any(9_u8)));
    opts.social_resolvers = Some(social);
    let html = transforming(Ok).render("{$v}: x\n\n{{ $v }} @ann\n", &opts)?;
    assert!(html.starts_with("<p>x "), "{html}");
    Ok(())
}

#[test]
fn a_failing_transform_keeps_the_view() -> Result<(), Error> {
    let host = transforming(|_| Err(Error::option("transform", "refused")));
    let result =
        host.render_with_diagnostics("{$v}: x\n\n{{ $v }}\n", &RenderOptions::default())?;
    assert_eq!(result.html, "<p>x</p>");
    let codes: Vec<_> = result.diagnostics.iter().map(|d| d.code.as_str()).collect();
    assert_eq!(codes, ["extension-transform-failed"]);
    Ok(())
}

/// 16 definitions of `depth` nested spans, each with a use of the next.
fn chain(depth: usize) -> String {
    let mut source = String::new();
    for i in 0..16 {
        let next = format!("{{{{ $s{} }}}}", i + 1);
        let body = if i == 15 { "X" } else { &next };
        let (open, close) = ("[".repeat(depth), "]{.x}".repeat(depth));
        let _ = writeln!(source, "{{$s{i}}}: {open}{body}{close}");
    }
    source
}

/// Runs `run` on the stack a thread gets by default.
fn on_default_stack<T: Send>(run: impl FnOnce() -> T + Send) -> T {
    thread::scope(|scope| {
        let thread = thread::Builder::new().stack_size(2 * 1024 * 1024);
        thread.spawn_scoped(scope, run).unwrap().join().unwrap()
    })
}

/// C2-N-093, and what a hook does with a view that deep before it hands it back or lets it go.
#[test]
fn hooks_hold_every_admitted_layer() {
    // A debug build needs most of the stack to parse 150 levels alone.
    let depth = if cfg!(debug_assertions) { 25 } else { 150 };
    let calls = Calls::default();
    let seen = calls.clone();
    let mut host = transforming(move |view| {
        seen.add("transform");
        let opts = RenderOptions::default();
        let nested = [
            api::render_tree(&view.clone(), &opts)?,
            Carve::new().render_tree(&view, &opts)?,
            transforming(Ok).render_tree(&view, &opts)?,
        ];
        assert!(nested.iter().all(|html| html.contains('X')));
        assert!(api::encode_tree(&view).contains("\"X\""));
        assert!(api::encode_envelope(&view).contains("\"X\""));
        let mut bare = api::EncodeOptions::default();
        bare.positions = false;
        assert!(api::encode_tree_with(&view, bare).contains("\"X\""));
        Err(Error::option("transform", "the view is dropped here"))
    });
    let seen = calls.clone();
    let render = move |node: &Node, cx: &RenderContext<'_>| {
        seen.add("renderer");
        let children = node.children().unwrap();
        assert_eq!(cx.plain_text(children), "X");
        drop(cx.blocks(children));
        Ok(cx.inlines(children))
    };
    host.register(hook(render, || ())).unwrap();
    let html = on_default_stack(|| {
        let source = chain(depth) + "\nSee {{ $s0 }} :hook[{{ $s0 }}]\n";
        let opts = RenderOptions::default();
        let html = host.render(source.as_str(), &opts).unwrap();
        assert_eq!(calls.take(), BTreeSet::from(["renderer", "transform"]));
        let before = host
            .parse(source.as_str(), &ParseOptions::default())
            .unwrap();
        let source = source.replace("See", "Now");
        let after = host
            .parse(source.as_str(), &ParseOptions::default())
            .unwrap();
        host.render_diff(&before, &after, &opts).unwrap();
        assert_eq!(calls.take(), BTreeSet::from(["renderer", "transform"]));
        html
    });
    let (open, close) = (
        "<span class=\"x\">".repeat(16 * depth),
        "</span>".repeat(16 * depth),
    );
    assert_eq!(html, format!("<p>See {open}X{close} {open}X{close}</p>"));
}

/// The writers walk a tree more often than a render, so this one is less deep.
#[test]
fn a_hook_writes_a_deep_view() {
    let host = transforming(|view| {
        let source = Carve::new().write(&view, &api::WriteOptions::default())?;
        let options = carve::export::ExportOptions::default();
        let markdown = carve::export::to_markdown(&view, &options)?.output;
        assert!(source.contains('X') && markdown.contains('X'));
        Ok(view)
    });
    let source = chain(25) + "\nSee {{ $s0 }}\n";
    let html = on_default_stack(|| host.render(source.as_str(), &RenderOptions::default()));
    assert!(html.unwrap().contains('X'));
}

/// A transform may put a node of its own in the view.
#[test]
fn a_transform_changes_the_view() -> Result<(), Error> {
    let host = transforming(|view| {
        let mut document = view.into_document();
        if let Some(Node::Paragraph(p)) = document.children.last_mut() {
            let mut text = Text::default();
            text.value = "!".into();
            p.children.push(Node::Text(Box::new(text)));
        }
        Tree::try_from_document(&document, &TreeReadOptions::default())
    });
    let html = host.render("{$v}: x\n\n{{ $v }}\n", &RenderOptions::default())?;
    assert_eq!(html, "<p>x!</p>");
    Ok(())
}
