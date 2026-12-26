//! C2-H-116: each authored attribute with a reserved name is one loss, whichever side of an extension node is written.
use carve::api::{
    self, Carve, Channel, Error, IncludeAnswer, Output, RenderContext, RenderOptions, Renderer,
    StandardExtension, extensions,
};
use carve::include::{Cause, Includes, Request};
use serde_json::{Value, json};
use std::sync::Arc;

type Checked = Result<(), Box<dyn std::error::Error>>;

const CONTAINERS: [StandardExtension; 5] = [
    StandardExtension::Details,
    StandardExtension::Spoiler,
    StandardExtension::Tabs,
    StandardExtension::CodeGroup,
    StandardExtension::ListTable,
];

/// Each source with the starts of the attribute losses. `@` stands for a span with a reserved attribute.
const SOURCES: &[(&str, usize)] = &[
    ("::: details S\nx @\n:::\n", 1),
    ("::: details \"S @\"\nx\n:::\n", 1),
    ("{data-carve-raw=x}\n::: details S\nx\n:::\n", 1),
    ("::: spoiler S\nx @\n:::\n", 1),
    (":spoiler[x @]\n", 1),
    (":::: tabs\n::: tab \"A @\"\nx @\n:::\n::::\n", 2),
    (
        "::: code-group\n{data-carve-raw=x}\n``` js \"a\"\nc\n```\n:::\n",
        1,
    ),
    ("::: list-table\n- - a\n  - x @\n:::\n", 1),
    (":::: details S\n::: spoiler T\nx @\n:::\n::::\n", 1),
    ("::: details S\n|= a |= b |\n| x @ | c |\n^ cap @\n:::\n", 2),
];

fn host(renderer: bool) -> Result<Carve, Error> {
    let mut host = Carve::new();
    for extension in CONTAINERS {
        host.enable_standard(extension, renderer)?;
    }
    Ok(host)
}

/// The entries of `code`, sorted by place: file and start.
fn places(
    host: &Carve,
    source: &str,
    code: &str,
    options: &RenderOptions,
) -> Result<Vec<Value>, Box<dyn std::error::Error>> {
    let rendered = host.render_with_diagnostics(source, options)?;
    let mut places = Vec::new();
    for entry in rendered
        .diagnostics
        .iter()
        .filter(|entry| entry.code == code)
    {
        let entry = serde_json::to_value(entry)?;
        places.push(json!([entry["file"], entry["range"]["startOffset"]]));
    }
    places.sort_by_key(ToString::to_string);
    Ok(places)
}

#[test]
fn a_container_reports_each_attribute_once() -> Checked {
    for (source, count) in SOURCES {
        let source = source.replace('@', "[t]{data-carve-raw=x}");
        let written = places(
            &host(true)?,
            &source,
            "carrier-attribute-dropped",
            &RenderOptions::default(),
        )?;
        let fallback = places(
            &host(false)?,
            &source,
            "carrier-attribute-dropped",
            &RenderOptions::default(),
        )?;
        assert_eq!(written.len(), *count, "{source}{written:?}");
        assert_eq!(written, fallback, "{source}");
    }
    Ok(())
}

#[test]
fn an_attribute_of_an_included_file_keeps_its_file() -> Checked {
    let mut options = RenderOptions::default();
    options.includes = Some(Includes::new(Arc::new(|request: &Request<'_>| {
        let text = match request.path {
            "a.crv" => "::: details S\nx [t]{data-carve-raw=x}\n\n{{ b.crv }}\n:::\n",
            "b.crv" => "y [t]{data-carve-raw=x}\n",
            _ => return Err(Cause::NotFound),
        };
        Ok(IncludeAnswer::new(
            text.as_bytes().to_vec(),
            request.path.to_string(),
        ))
    })));
    let (a, b) = (json!(["a.crv", 20]), json!(["b.crv", 6]));
    for (source, expected) in [
        ("::: details S\n{{ b.crv }}\n:::\n", vec![b.clone()]),
        ("{{ a.crv }}\n", vec![a.clone(), b.clone()]),
        ("::: details S\n{{ a.crv }}\n:::\n", vec![a, b]),
    ] {
        let found = places(&host(true)?, source, "carrier-attribute-dropped", &options)?;
        assert_eq!(found, expected, "{source}");
    }
    Ok(())
}

struct Fails;

impl Renderer for Fails {
    fn render(&self, _: &api::ast::Node, _: &RenderContext<'_>) -> Result<Output, Error> {
        Err(Error::option("demo", "fails"))
    }
}

/// The core writes the fallback of a node whose renderer fails, so its attributes are reported there.
#[test]
fn a_failed_renderer_reports_the_attributes_of_the_fallback() -> Checked {
    let mut bundle = extensions::details(extensions::DetailsOptions::default()).without_renderers();
    bundle.extensions = bundle
        .extensions
        .into_iter()
        .map(|extension| extension.with_renderer(Channel::Interactive, Fails))
        .collect();
    let mut host = Carve::new();
    host.register(bundle)?;
    let source = "::: details S\nx [t]{data-carve-raw=x}\n:::\n";
    let options = RenderOptions::default();
    assert_eq!(
        places(&host, source, "extension-renderer-failed", &options)?.len(),
        1
    );
    assert_eq!(
        places(&host, source, "carrier-attribute-dropped", &options)?,
        [json!([null, 20])]
    );
    Ok(())
}

/// Only a supplied tree gives a column attributes or a caption its short form.
#[test]
fn a_column_and_a_short_caption_in_a_slot_are_reported_once() -> Checked {
    let attrs = json!({"keyValues": [["data-carve-raw", "x"]]});
    let text = json!({"type": "text", "value": "a"});
    let table = json!({
        "type": "table",
        "columns": [{"type": "table_column", "attrs": attrs}],
        "caption": {
            "type": "caption",
            "children": [{"type": "paragraph", "children": [text]}],
            "short": [{"type": "span", "attrs": attrs, "children": [text]}],
        },
        "children": [{"type": "table_body", "children": [
            {"type": "table_row", "children": [
                {"type": "table_cell", "header": false, "children": [{"type": "paragraph", "children": [text]}]},
            ]},
        ]}],
    });
    let tree = json!({
        "type": "document",
        "astVersion": "3.0",
        "extensions": [{"name": "carve.details", "version": "1", "required": false, "slots": ["title", "body"]}],
        "children": [{
            "type": "block_extension",
            "name": "carve.details",
            "version": "1",
            "children": [],
            "slots": {"body": [table]},
            "fallback": [table],
        }],
    });
    let tree = api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default())?;
    for renderer in [true, false] {
        let rendered =
            host(renderer)?.render_tree_with_diagnostics(&tree, &RenderOptions::default())?;
        let codes = rendered
            .diagnostics
            .iter()
            .filter(|entry| entry.code == "carrier-attribute-dropped");
        assert_eq!(codes.count(), 2, "renderer {renderer}");
    }
    Ok(())
}
