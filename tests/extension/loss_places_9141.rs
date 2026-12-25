//! C2-A-173, C2-H-205: each loss of an extension node names that node, in the order the render reaches it.
use carve::api::{
    self, Carve, Channel, Element, Error, Output, RenderContext, RenderOptions, Renderer,
    StandardExtension, extensions,
};

type Checked = Result<(), Box<dyn std::error::Error>>;

#[derive(Clone, Copy)]
enum Demo {
    Fails,
    Denied,
}

impl Renderer for Demo {
    fn render(&self, _: &api::ast::Node, _: &RenderContext<'_>) -> Result<Output, Error> {
        match self {
            Self::Fails => Err(Error::option("demo", "fails")),
            Self::Denied => Ok(Element::new("a")
                .with_attribute("href", "javascript:x")
                .into()),
        }
    }
}

fn host(renderer: Option<Demo>) -> Result<Carve, Error> {
    let mut bundle = extensions::mermaid(extensions::PresetOptions::default()).without_renderers();
    if let Some(demo) = renderer {
        bundle.extensions = bundle
            .extensions
            .into_iter()
            .map(|extension| extension.with_renderer(Channel::Interactive, demo))
            .collect();
    }
    let mut host = Carve::new();
    host.register(bundle)?;
    host.enable_standard(StandardExtension::Tabs, true)?;
    host.enable_standard(StandardExtension::Spoiler, false)?;
    Ok(host)
}

/// The losses as `code path start-end`.
fn losses(host: &Carve, source: &str) -> Result<Vec<String>, Error> {
    let rendered = host.render_with_diagnostics(source, &RenderOptions::default())?;
    Ok(rendered
        .diagnostics
        .iter()
        .filter(|entry| entry.channel == "render-loss")
        .map(|entry| {
            let path = entry.path.as_deref().unwrap_or("(no path)");
            let range = entry.range.map_or_else(
                || "(no range)".to_string(),
                |range| format!("{}-{}", range.start_offset, range.end_offset),
            );
            format!("{} {path} {range}", entry.code)
        })
        .collect())
}

/// Every host with its source, the path of the claimed fence and its range.
const HOSTS: &[(&str, &str, &str)] = &[
    (
        ":::figure\n```mermaid\n```\n^ #\n:::\n",
        "/children/0/children/0",
        "10-28",
    ),
    ("```mermaid\na\n```\n^ c\n", "/children/0", "0-20"),
    ("```mermaid\na\n```\n", "/children/0", "0-16"),
    (
        "::: note\n```mermaid\na\n```\n:::\n",
        "/children/0/children/0",
        "9-25",
    ),
    (
        "> ```mermaid\n> a\n> ```\n",
        "/children/0/children/0",
        "2-22",
    ),
    (
        "- a\n\n  ```mermaid\n  a\n  ```\n",
        "/children/0/children/0/children/1",
        "7-27",
    ),
    (
        ":::: tabs\n::: tab \"T\"\n```mermaid\na\n```\n:::\n::::\n",
        "/children/0/slots/tabs/0/slots/body/0",
        "22-38",
    ),
    (
        ":::: grid\n::: figure\n```mermaid\na\n```\n^ c\n:::\n::::\n",
        "/children/0/children/0/children/0",
        "21-41",
    ),
    (
        "x[^n]\n\n[^n]: q\n\n    ```mermaid\n    a\n    ```\n",
        "/children/1/children/1",
        "20-44",
    ),
    (
        "::: list-table\n- - a\n  - ```mermaid\n    a\n    ```\n:::\n",
        "/children/0/children/0/children/0/children/0/children/1/children/0",
        "25-49",
    ),
];

#[test]
fn every_loss_of_a_claimed_fence_names_the_fence() -> Checked {
    for (renderer, code) in [
        (None, "extension-fallback-rendered"),
        (Some(Demo::Fails), "extension-renderer-failed"),
        (Some(Demo::Denied), "destination-denied"),
    ] {
        let host = host(renderer)?;
        for (source, path, range) in HOSTS {
            assert_eq!(
                losses(&host, source)?,
                [format!("{code} {path} {range}")],
                "{source}"
            );
        }
    }
    Ok(())
}

#[test]
fn an_extension_stands_before_the_attribute_it_drops() -> Checked {
    let source = "{data-marker=x}\n```mermaid\n```\n^ c\n\n{data-marker=y}\n# h :spoiler[s]{data-marker=z}\n";
    for (renderer, code) in [
        (None, "extension-fallback-rendered"),
        (Some(Demo::Fails), "extension-renderer-failed"),
        (Some(Demo::Denied), "destination-denied"),
    ] {
        assert_eq!(
            losses(&host(renderer)?, source)?,
            [
                &format!("{code} /children/0 0-34"),
                "carrier-attribute-dropped /children/0 1-14",
                "carrier-attribute-dropped /children/1 37-50",
                "extension-fallback-rendered /children/1/children/1 56-82",
                "carrier-attribute-dropped /children/1/children/1 68-81",
            ]
        );
    }
    Ok(())
}

/// The notes are written after the document, in the order of their marks.
#[test]
fn an_extension_in_a_note_stands_behind_the_document() -> Checked {
    let source =
        "x[^n]\n\n[^n]: q\n\n    {data-marker=x}\n    ```mermaid\n    ```\n\n{data-marker=y}\npp\n";
    let codes: Vec<String> = losses(&host(None)?, source)?
        .iter()
        .filter_map(|entry| entry.rsplit_once(' ').map(|(place, _)| place.to_string()))
        .collect();
    assert_eq!(
        codes,
        [
            "carrier-attribute-dropped /children/2",
            "extension-fallback-rendered /children/1/children/1",
            "carrier-attribute-dropped /children/1/children/1",
        ]
    );
    Ok(())
}

/// C2-H-205: a `footnotes` directive writes the notes where it stands.
#[test]
fn placed_notes_stand_before_the_blocks_behind_them() -> Checked {
    let source =
        "x[^n]\n\n[^n]: :spoiler[s]{data-marker=x}\n\n::: footnotes\n:::\n\n:spoiler[b] c\n";
    let found = losses(&host(None)?, source)?;
    let places: Vec<&str> = found
        .iter()
        .filter_map(|entry| Some(entry.rsplit_once(' ')?.0))
        .collect();
    assert_eq!(
        places,
        [
            "extension-fallback-rendered /children/1/children/0/children/0",
            "carrier-attribute-dropped /children/1/children/0/children/0",
            "extension-fallback-rendered /children/3/children/0",
        ]
    );
    Ok(())
}

/// Denies a value of its element, which holds the children of the node.
struct Wraps;

impl Renderer for Wraps {
    fn render(&self, node: &api::ast::Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
        let api::ast::Node::BlockExtension(ext) = node else {
            return Err(Error::option("demo", "not a block extension"));
        };
        Ok(Element::new("div")
            .with_attribute("cite", "javascript:x")
            .with_child(cx.blocks(&*ext.children))
            .into())
    }
}

#[test]
fn a_denied_value_stands_before_the_losses_of_the_content_behind_it() -> Checked {
    let mut host = Carve::new();
    host.enable_standard(StandardExtension::Spoiler, false)?;
    let declaration = api::ExtensionDeclaration::new("ex.wrap", "1");
    host.register_extension(
        api::Extension::new(declaration).with_renderer(Channel::Interactive, Wraps),
    )?;
    let text =
        serde_json::json!({"type": "paragraph", "children": [{"type": "text", "value": "a"}]});
    let node = |name: &str, children: &[serde_json::Value]| {
        serde_json::json!({"type": "block_extension", "name": name, "version": "1",
            "children": children, "fallback": [text]})
    };
    let declared = |name: &str| serde_json::json!({"name": name, "version": "1", "required": false, "slots": []});
    let tree = serde_json::json!({"type": "document", "astVersion": "3.0",
        "extensions": [declared("ex.none"), declared("ex.wrap")],
        "children": [node("ex.wrap", &[node("ex.none", &[])])]});
    let tree = api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default())?;
    let rendered = host.render_tree_with_diagnostics(&tree, &RenderOptions::default())?;
    let found: Vec<_> = rendered
        .diagnostics
        .iter()
        .map(|entry| (entry.code.as_str(), entry.path.as_deref()))
        .collect();
    assert_eq!(
        found,
        [
            ("destination-denied", Some("/children/0")),
            (
                "extension-fallback-rendered",
                Some("/children/0/children/0")
            ),
        ]
    );
    Ok(())
}

/// C2-N-093: a copy of a snippet names the use, and has the position of the definition.
#[test]
fn a_loss_in_a_snippet_copy_has_a_place() -> Checked {
    let source = "{$s}: a :spoiler[t]\n\nx {{ $s }}\n";
    assert_eq!(
        losses(&host(None)?, source)?,
        ["extension-fallback-rendered /children/0/children/1 8-19"]
    );
    Ok(())
}

/// C2-N-087: a loss in an included file names that file and the include.
#[test]
fn a_loss_in_an_included_file_names_the_file_and_the_include() -> Checked {
    let mut options = RenderOptions::default();
    options.includes = Some(api::Includes::new(std::sync::Arc::new(|request| {
        Ok(api::IncludeAnswer::new(
            b"```mermaid\na\n```\n^ c\n".to_vec(),
            request.path.to_string(),
        ))
    })));
    for renderer in [None, Some(Demo::Fails), Some(Demo::Denied)] {
        let rendered =
            host(renderer)?.render_with_diagnostics("a\n\n{{ part.crv }}\n", &options)?;
        let found = serde_json::to_value(&rendered.diagnostics)?;
        let loss = found
            .as_array()
            .into_iter()
            .flatten()
            .find(|entry| entry["channel"] == "render-loss")
            .ok_or("no loss")?;
        assert_eq!(loss["path"], "/children/1/children/0");
        assert_eq!(loss["file"], "part.crv");
        assert_eq!(
            loss["range"],
            serde_json::json!({"startOffset": 0, "endOffset": 20})
        );
        assert_eq!(
            loss["includedBy"],
            serde_json::json!([{"range": {"startOffset": 3, "endOffset": 17}}])
        );
    }
    Ok(())
}
