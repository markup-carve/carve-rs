//! carve#7541: a claimed node is written and read back with the terms and link keys its document defines.

use carve::api::ast::{BlockExtension, LeafExtension, Node};
use carve::api::extensions::{Bundle, Claim, Claimed, Form, Matcher};
use carve::api::{Carve, Extension, ExtensionDeclaration, Options, WriteOptions};
use serde_json::{Value, json};
use std::sync::Arc;

const DEFINITIONS: &str = "*[API]: exp\n\n*[SQL]: lang\n\n[r]: https://x.org\n\n";

fn leaf_claim(claim: &Claim<'_>) -> Option<Claimed> {
    let Node::LeafExtension(leaf) = claim.node else {
        return None;
    };
    let mut core = LeafExtension::default();
    core.name = claim.name.into();
    core.children = leaf.children.clone();
    let mut ext = BlockExtension::default();
    ext.name = "test.leaf".into();
    ext.version = "1".into();
    ext.fallback = vec![Node::LeafExtension(Box::new(core))].into();
    Some(Claimed::Block(ext))
}

fn host(render: bool) -> Carve {
    let mut host = Carve::new();
    for name in [
        "carve.glossary",
        "carve.wiki",
        "carve.details",
        "carve.tabs",
        "carve.fencedRender.mermaid",
    ] {
        host.enable_standard(name, render).unwrap();
    }
    host.enable_standard("carve.cite", false).unwrap();
    host.register({
        let mut value = Bundle::default();
        value.extensions = vec![{
            let mut value = Extension::new(carve::api::ExtensionDeclaration::new("", ""));
            value.declaration = {
                let mut value = ExtensionDeclaration::new("", "");
                value.name = "test.leaf".into();
                value.version = "1".into();
                value.required = false;
                value.slots = Vec::new();
                value
            };
            value.renderers = Vec::new();
            value.transform = None;
            value
        }];
        value.matchers = vec![{
            let mut value = Matcher::new("", Form::Div, "", Box::new(|_: &Claim<'_>| None));
            value.extension = "test.leaf".into();
            value.form = Form::Leaf;
            value.name = "lf".into();
            value.claimer = Box::new(leaf_claim);
            value
        }];
        value
    })
    .unwrap();
    host
}

fn format(source: &str) -> String {
    Carve::new()
        .format(source, &carve::api::FormatOptions::default())
        .unwrap()
}

/// The source a writer without the extensions gives back, and the codes of both passes.
fn round_trip(host: &Carve, source: &str) -> (String, Vec<String>) {
    let parsed = host
        .parse_with_diagnostics(source, &Options::default())
        .unwrap();
    let written = Carve::new()
        .write_with_diagnostics(&parsed.tree, &WriteOptions::default())
        .unwrap();
    let codes = parsed.diagnostics.iter().chain(&written.diagnostics);
    (written.output, codes.map(|e| e.code.to_string()).collect())
}

#[test]
fn c2_x_051_links_a_glossary_term_that_is_also_an_abbreviation() {
    let source = "*[API]: exp\n\nSee :term[API].\n\n::: glossary\n:: API\n: An interface.\n:::\n";
    let rendered = host(true)
        .render_with_diagnostics(source, &Options::default())
        .unwrap();
    assert!(
        rendered.diagnostics.is_empty(),
        "{:?}",
        rendered.diagnostics
    );
    assert_eq!(
        rendered.html,
        r##"<p>See <a href="#gloss-API" class="term"><abbr title="exp">API</abbr></a>.</p>
<div class="glossary">
  <dl class="glossary">
    <dt id="gloss-API"><abbr title="exp">API</abbr></dt>
    <dd>An interface.</dd>
  </dl>
</div>"##
    );
}

#[test]
fn c2_x_023_c2_x_026_claims_each_content_and_writes_it_back_without_a_loss() {
    let host = host(false);
    let contents = [
        "API",
        "the API call",
        "API and SQL",
        "*API* x",
        "[API](https://a.b)",
        "[r]",
        "[API][r]",
        "\\[r\\]",
        ":wiki[API] x",
    ];
    for content in contents {
        for form in [
            format!("See :term[{content}].\n"),
            format!("See :wiki[{content}].\n"),
            format!("See :cite[{content}].\n"),
            format!("::lf[{content}]\n"),
            format!("::: details \"The API\"\n{content}\n:::\n"),
            format!("> ::: details\n> {content}\n> :::\n"),
            format!("- ::: details\n  {content}\n  :::\n"),
            format!(":::: tabs\n::: tab \"API\"\n{content}\n:::\n::::\n"),
        ] {
            let source = format(&(DEFINITIONS.to_string() + &form));
            assert_eq!(round_trip(&host, &source), (source, Vec::new()));
        }
    }
}

#[test]
fn c2_x_023_a_source_form_reads_back_in_its_block() {
    let host = host(false);
    for source in [
        "::: details\n*[Z]: no\n:::\n",
        "::: details\n[^n]: x\n:::\n",
        "[r]: https://x.org\n\n::: details\n*[Z]: \\[r\\]\n:::\n",
        "```mermaid\ngraph TD\n  A-->B\n```\n",
        "> ::: details\n> x\n> :::\n",
        "::::\n::: details\nx\n:::\n::::\n",
    ] {
        assert_eq!(round_trip(&host, source), (format(source), Vec::new()));
    }
}

#[test]
fn c2_n_023_c2_n_054_claims_an_included_node_in_the_scope_of_its_files() {
    let resolver = Arc::new(|request: &carve::include::Request<'_>| {
        let text = match request.path {
            "outer.crv" => "See :term[API] and :term[[r]].\n\n::: details\nAPI\n:::\n",
            _ => {
                "*[API]: other\n\n*[Own]: own\n\n[q]: /q\n\nSee :term[API Own] and :wiki[Own [q]].\n\n:::: tabs\n::: tab \"Own\"\nOwn [q]\n:::\n::::\n"
            }
        };
        Ok((text.as_bytes().to_vec(), request.path.to_string()))
    });
    let opts = {
        let mut value = Options::default();
        value.includes = Some(carve::include::Includes::new(resolver));
        value
    };
    for file in ["outer.crv", "own.crv"] {
        let source = format!("{DEFINITIONS}{{{{ {file} }}}}\n\n:term[API]\n");
        let rendered = host(true).render_with_diagnostics(&source, &opts).unwrap();
        assert!(
            rendered.diagnostics.is_empty(),
            "{:?}",
            rendered.diagnostics
        );
    }
}

/// The cases CC-2960 to CC-2962 of the spec repository.
#[test]
fn c2_x_051_cc_2960_to_cc_2962() {
    for (source, options, html) in [
        (
            "*[API]: exp\n\nSee :term[API].\n",
            json!({"extensions": ["carve.term"], "renderers": {"carve.term": "standard"}}),
            r#"<p>See <span class="term"><abbr title="exp">API</abbr></span>.</p>"#,
        ),
        (
            "*[doe]: exp\n\nSee :cite[doe].\n\n::: references\n:: doe\n: Doe.\n:::\n",
            json!({"extensions": ["carve.cite"], "renderers": {"carve.cite": "standard"}}),
            "<p>See [<a href=\"#ref-doe\" data-cite-key=\"doe\">1</a>].</p>\n<div class=\"references\">\n  <ol class=\"references\">\n    <li id=\"ref-doe\">Doe.</li>\n  </ol>\n</div>",
        ),
        (
            "*[API]: exp\n\n:wiki[API]\n",
            json!({"extensions": ["carve.wiki"]}),
            "<p>API</p>",
        ),
    ] {
        let request =
            json!({"call": "renderWithDiagnostics", "source": source, "options": options});
        let answer: Value =
            serde_json::from_str(&carve::api::json::call(&request.to_string())).unwrap();
        assert_eq!(answer["ok"]["html"], html, "{answer}");
        let reported = answer["ok"]["diagnostics"].to_string();
        assert!(
            !reported.contains("extension-transform-failed"),
            "{reported}"
        );
    }
}
