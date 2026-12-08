//! carve-rs#4366: the hosted render of a source runs in one arena. It must
//! give the HTML and the record of the public parse and tree render.
use carve::api::{Carve, Options, extensions};

fn hosts() -> Vec<Carve> {
    [
        "carve.details",
        "carve.wiki",
        "carve.codeGroup",
        "carve.listTable",
    ]
    .into_iter()
    .map(|name| {
        let mut host = Carve::new();
        host.enable_standard(name, carve::api::StandardOptions::new().with_renderer(true))
            .unwrap();
        host
    })
    .chain(std::iter::once({
        let mut host = Carve::new();
        host.register(extensions::details(extensions::DetailsOptions::default()))
            .unwrap();
        host.register(extensions::code_callouts(
            extensions::CodeCalloutsOptions::default(),
        ))
        .unwrap();
        host
    }))
    .collect()
}

#[test]
fn arena_render_matches_the_tree_path() {
    let opts = Options::default();
    let bodies = [
        "::: details \"More\"\nHidden [^n].\n:::\n\n[^n]: note\n",
        "::: code-group\n```js [NPM]\nnpm i\n```\n\n```sh\nyarn add\n```\n:::\n",
        "See [[Home Page]] and [[Other|label]].\n",
        "::: list-table\n- - a\n  - b\n:::\n",
        "# A {#x}\n\n# B {#x}\n\nNo claim here.\n",
        "```js\nlet a = 1 <1>\n```\n<1> One\n",
    ];
    for host in hosts() {
        for body in bodies {
            for source in [
                body.to_string(),
                format!("> {}", body.replace('\n', "\n> ")),
                format!("- {}", body.replace('\n', "\n  ")),
            ] {
                let direct = host
                    .render_with_diagnostics(source.as_str(), &opts)
                    .unwrap();
                let parsed = host.parse_with_diagnostics(source.as_str(), &opts).unwrap();
                let tree = host
                    .render_tree_with_diagnostics(&parsed.tree, &opts)
                    .unwrap();
                assert_eq!(direct.html, tree.html, "{source}");
                let codes = |d: &[carve::api::Entry]| {
                    d.iter().map(|e| e.code.to_string()).collect::<Vec<_>>()
                };
                let mut both = codes(&parsed.diagnostics);
                both.extend(codes(&tree.diagnostics));
                assert_eq!(codes(&direct.diagnostics), both, "{source}");
            }
        }
    }
}

/// A host claimer sees the resolved tree in a render as in `parse`: here the
/// generated id of a heading in the div body.
#[test]
fn a_host_claimer_reads_resolved_nodes_in_a_render() {
    struct Summary;
    impl carve::api::Renderer for Summary {
        fn render(
            &self,
            node: &carve::api::ast::ArenaNode<'_>,
            cx: &carve::api::RenderContext<'_>,
        ) -> Result<carve::api::Output, carve::api::Error> {
            let carve::api::ast::ArenaNode::BlockExtension(ext) = node else {
                return Err(carve::api::Error::option(
                    "summary",
                    "the test renderer refuses it",
                ));
            };
            let Some(title) = ext.slots.and_then(|slots| slots.get("title")) else {
                return Err(carve::api::Error::option(
                    "summary title",
                    "the test renderer refuses it",
                ));
            };
            let title: Vec<carve::api::ast::Node> =
                carve::ast::owned::wire::from_value(title.clone()).map_err(|_| {
                    carve::api::Error::option("title slot", "the test renderer refuses it")
                })?;
            Ok(cx.inlines(title.as_slice()))
        }
    }
    let mut declaration = carve::api::ExtensionDeclaration::new("test.idProbe", "1");
    declaration.slots = vec!["title".into(), "body".into()];
    let mut bundle = extensions::Bundle::default();
    bundle.extensions.push(
        carve::api::Extension::new(declaration)
            .with_renderer(carve::api::Channel::Interactive, Summary),
    );
    let claimer = |claim: &extensions::Claim<'_>| {
        let first = match claim.node {
            carve::api::ast::Node::Div(div) => div.children.first(),
            _ => None,
        };
        let id = match first {
            Some(carve::api::ast::Node::Heading(heading)) => heading.generated_id.as_deref(),
            _ => None,
        }
        .unwrap_or("none")
        .to_owned();
        let title = serde_json::json!([{"type": "text", "value": format!("id {id}")}]);
        carve::ast::owned::wire::from_value(serde_json::json!({
            "name": "test.idProbe", "version": "1",
            "children": [], "slots": {"title": title, "body": []},
            "fallback": [{"type": "paragraph", "children": title}],
        }))
        .ok()
        .map(extensions::Claimed::Block)
    };
    bundle.matchers.push(extensions::Matcher::new(
        "test.idProbe",
        extensions::Form::Div,
        "details",
        claimer,
    ));
    let mut host = Carve::new();
    host.register(bundle).unwrap();
    let opts = Options::default();
    let source = "::: details\n## Hello\n:::\n";
    let direct = host.render(source, &opts).unwrap();
    let tree = host
        .render_tree(&host.parse(source, &opts).unwrap(), &opts)
        .unwrap();
    assert_eq!(direct, tree);
    assert!(direct.contains("id Hello"), "{direct}");
}

fn fenced_hosts() -> Vec<Carve> {
    let build = |kind: &'static str| -> extensions::DiagramBuilder {
        extensions::DiagramBuilder::new(move |r| {
            Ok(format!("<svg>{kind}:{}</svg>", r.source.len()))
        })
    };
    let mut all = Carve::new();
    all.register(extensions::mermaid(extensions::PresetOptions::default()))
        .unwrap();
    all.register(extensions::math_block(
        extensions::MathBlockOptions::default(),
    ))
    .unwrap();
    all.register(extensions::code_group(
        extensions::CodeGroupOptions::default(),
    ))
    .unwrap();
    all.register(extensions::code_callouts(
        extensions::CodeCalloutsOptions::default(),
    ))
    .unwrap();
    let mut statics = Carve::new();
    statics
        .register(extensions::mermaid({
            let mut value = extensions::PresetOptions::default();
            value.build = Some(build("mermaid"));
            value.wrap_in_figure = true;
            value
        }))
        .unwrap();
    statics
        .register(extensions::chart(extensions::PresetOptions::default()))
        .unwrap();
    statics
        .register(extensions::math_block({
            let mut value = extensions::MathBlockOptions::default();
            value.build = Some(extensions::MathBuilder::new(|r| {
                Ok(format!("<math>{}</math>", r.tex))
            }));
            value
        }))
        .unwrap();
    statics
        .register(extensions::code_group({
            let mut value = extensions::CodeGroupOptions::default();
            value.mode = extensions::CodeGroupMode::Aria;
            value
        }))
        .unwrap();
    vec![all, statics]
}

/// The typed claims of a source render give what the JSON claims of
/// `parse` give, and the typed renderers what the tree render gives.
#[test]
fn typed_claims_match_the_tree_path() {
    let bodies = [
        "{#m .wide role=note}\n```mermaid\ngraph TD; A-->B & <x>\n```\n",
        "{aria-label=Flow}\n```mermaid \"A *title*\"\ngraph\n```\n",
        "```chart\n{\"a\": \"</script>\"}\n```\n",
        "{.big role=x}\n```math\na < b\n```\n",
        "{#g .code-group .more selected=no}\n::: code-group\n%% note\n```js [NPM] {selected}\nnpm i\n```\n\n```mermaid\ngraph\n```\n:::\n",
        "::: code-group \"Install [r]\"\n```sh\nyarn <1>\n```\n:::\n<1> Run [r]\n\n[r]: /dest\n",
        "::: code-group\n```js\na\n```\n\nNot code.\n:::\n",
        "::: code-group\n:::\n",
        "{#c .x}\n```js\nlet a = 1 <1>\nlet b <2>\n```\n{.list}\n<1> *One*\n<2> Two [x](u)\n",
    ];
    let mut seen = std::collections::BTreeSet::new();
    for opts in [
        Options::default(),
        {
            let mut value = Options::default();
            value.source_lines = true;
            value
        },
        {
            let mut value = Options::default();
            value.mode = carve::api::Mode::Static;
            value
        },
    ] {
        for host in fenced_hosts() {
            for body in bodies {
                for source in [
                    body.to_string(),
                    format!("> {}", body.replace('\n', "\n> ")),
                    format!("- {}", body.replace('\n', "\n  ")),
                    format!("::: note\n{body}:::\n"),
                ] {
                    let direct = host
                        .render_with_diagnostics(source.as_str(), &opts)
                        .unwrap();
                    let parsed = host.parse_with_diagnostics(source.as_str(), &opts).unwrap();
                    let tree = host
                        .render_tree_with_diagnostics(&parsed.tree, &opts)
                        .unwrap();
                    assert_eq!(direct.html, tree.html, "{source}");
                    for mark in [
                        "class=\"mermaid",
                        "<svg>",
                        "math display",
                        "<math>",
                        "code-group",
                        "data-callout",
                        "role=\"tab\"",
                    ] {
                        if direct.html.contains(mark) {
                            seen.insert(mark);
                        }
                    }
                }
            }
        }
    }
    assert_eq!(seen.len(), 7, "{seen:?}");
}
