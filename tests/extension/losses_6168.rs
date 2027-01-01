//! The claim of a bundle matcher in a write, and the losses of a tree without positions: C2-X-049, C2-H-205, C2-A-173.

use carve::api::ast::Node;
use carve::api::{
    self, Carve, Channel, Element, Error, Extension, ExtensionDeclaration, Output, RenderContext,
    RenderOptions, Renderer, TreeReadOptions, WriteOptions,
};
use carve::export::{ExportOptions, to_markdown};
use serde_json::{Value, json};

type Failure = Box<dyn std::error::Error>;

fn call(request: &Value) -> Result<Value, Failure> {
    let mut reply: Value = serde_json::from_str(&api::json::call(&request.to_string()))?;
    if reply["ok"].is_null() {
        return Err(reply.to_string().into());
    }
    Ok(reply["ok"].take())
}

fn write(
    name: &str,
    node: &Value,
    slots: &[&str],
    extensions: &[&str],
) -> Result<(String, Vec<String>), Failure> {
    let document = json!({"type": "document", "astVersion": "3.0",
        "extensions": [{"name": name, "version": "1", "required": false, "slots": slots}],
        "children": [{"type": "paragraph", "children": [node]}]});
    let tree = api::decode_tree(&document.to_string(), &TreeReadOptions::default())?;
    let mut options = WriteOptions::default();
    for name in extensions {
        options.extensions.push(name.parse()?);
    }
    let written = Carve::new().write_with_diagnostics(&tree, &options)?;
    let losses = written.diagnostics.iter();
    let losses = losses.map(|l| format!("{} {}", l.code, l.path.as_deref().unwrap_or("-")));
    Ok((written.source, losses.collect()))
}

#[test]
fn a_node_that_its_enabled_matcher_does_not_give_is_written_as_its_fallback() -> Result<(), Failure>
{
    let lost = [
        "field-unspellable /extensions",
        "structure-unspellable /children/0/children/0",
    ];
    let lost = lost.map(str::to_string).to_vec();
    for (name, source, slots) in [
        ("carve.spoiler", "spoiler", &[][..]),
        ("carve.term", "term", &["text"][..]),
        ("carve.indexTerm", "index", &["term"][..]),
        ("carve.colorSwatch", "color", &["value"][..]),
    ] {
        let content = json!([{"type": "text", "value": "a"}]);
        let mut node = json!({"type": "inline_extension", "name": name, "version": "1",
            "children": [], "fallback": [{"type": "text", "value": "wrong"}],
            "source": {"form": "inline", "name": source, "body": "a"}});
        for slot in slots {
            node["slots"] = json!({*slot: content});
        }
        let written = write(name, &node, slots, &[name])?;
        assert_eq!(written, ("wrong\n".to_string(), lost.clone()), "{name}");
        // Without the matcher the source reads back as the core node.
        let written = write(name, &node, slots, &[])?;
        assert_eq!(written, (format!(":{source}[a]\n"), Vec::new()), "{name}");
    }
    Ok(())
}

#[test]
fn a_source_name_that_the_enabled_matcher_does_not_know_is_lost() -> Result<(), Failure> {
    let node = json!({"type": "inline_extension", "name": "carve.spoiler", "version": "1",
        "children": [], "fallback": [{"type": "text", "value": "a"}],
        "source": {"form": "inline", "name": "other", "body": "a"}});
    let (written, lost) = write("carve.spoiler", &node, &[], &["carve.spoiler"])?;
    assert_eq!(written, "a\n");
    assert_eq!(
        lost,
        [
            "field-unspellable /extensions",
            "structure-unspellable /children/0/children/0"
        ]
    );
    Ok(())
}

#[test]
fn a_node_that_its_enabled_matcher_gives_keeps_its_source() -> Result<(), Failure> {
    for (name, source) in [
        ("carve.spoiler", "a :spoiler[b *c*] :spoiler[]{.x}\n"),
        ("carve.spoiler", ":spoiler[a :spoiler[b]]\n"),
        ("carve.term", "a :term[b *c*] :term[x]\n"),
        ("carve.indexTerm", "a :index[b *c*] :index[x]\n"),
        ("carve.colorSwatch", "a :color[red] :color[#fff]{.x}\n"),
    ] {
        let parse = json!({"call": "parse", "source": source, "options": {"extensions": [name]}});
        let tree = call(&parse)?["tree"].take();
        assert!(tree.to_string().contains(name), "{tree}");
        let written = call(&json!({"call": "writeWithDiagnostics", "tree": tree,
            "options": {"extensions": [name]}}))?;
        assert_eq!(written["output"], source, "{written}");
        assert_eq!(written["diagnostics"], json!([]), "{source}");
    }
    Ok(())
}

/// The citation in the spoiler is claimed by a bundle that the writer knows by the name of its node alone.
#[test]
fn a_claim_that_holds_a_node_of_another_bundle_keeps_its_source() -> Result<(), Failure> {
    let source = ":spoiler[:cite[:term[Hello]] :term[other]]\n";
    let options = json!({"extensions": ["carve.spoiler", "carve.references", "carve.term"]});
    let parse = json!({"call": "parse", "source": source, "options": options});
    let tree = call(&parse)?["tree"].take();
    let request = json!({"call": "writeWithDiagnostics", "tree": tree, "options": options});
    let written = call(&request)?;
    assert_eq!(written["output"], source, "{written}");
    assert_eq!(written["diagnostics"], json!([]));

    // The matcher of the changed name gives another node, whatever its content is.
    let parse = json!({"call": "parse", "source": ":spoiler[:other[a]]\n", "options": options});
    let mut tree = call(&parse)?["tree"].take();
    tree["children"][0]["children"][0]["source"]["name"] = json!("term");
    let request = json!({"call": "writeWithDiagnostics", "tree": tree, "options": options});
    let written = call(&request)?;
    let lost = [0, 1].map(|at| &written["diagnostics"][at]["path"]);
    assert_eq!(lost, ["/extensions", "/children/0/children/0"], "{written}");
    Ok(())
}

/// The content of the source reads as an abbreviation in this place, and as text where a letter follows.
#[test]
fn a_claim_is_checked_with_the_content_that_its_place_gives() -> Result<(), Failure> {
    let source = ":spoiler[ABC]x\n\n*[ABC]: meaning\n";
    let options = json!({"extensions": ["carve.spoiler"]});
    let parse = json!({"call": "parse", "source": source, "options": options});
    let mut tree = call(&parse)?["tree"].take();
    let spoiler = tree["children"][0]["children"][0].take();
    for before in ["11{%%}", "a "] {
        let content = json!([{"type": "text", "value": before}, spoiler]);
        tree["children"][0]["children"] = content;
        let request = json!({"call": "writeWithDiagnostics", "tree": tree, "options": options});
        let written = call(&request)?;
        let losses = written["diagnostics"].as_array().ok_or("no record")?;
        let below = |loss: &Value| {
            let path = loss["path"].as_str();
            path.is_some_and(|path| path.starts_with("/children/0/children/1"))
        };
        assert!(!losses.is_empty() && losses.iter().all(below), "{written}");
    }
    Ok(())
}

/// The losses of the Markdown export as `code path`, the same with and without positions.
fn markdown(source: &str) -> Result<Vec<String>, Failure> {
    let [with, without] = [true, false].map(|positions| {
        let mut parsing = api::ParseOptions::default();
        parsing.positions = positions;
        let tree = api::parse(source, &parsing)?;
        let mut options = ExportOptions::default();
        options.profile = api::Profile::Article;
        let written = to_markdown(&tree, &options)?;
        let losses = written.diagnostics.iter();
        let losses = losses.map(|l| format!("{} {}", l.code, l.path.as_deref().unwrap_or("-")));
        Ok::<Vec<String>, Failure>(losses.collect())
    });
    let without = without?;
    assert_eq!(without, with?, "{source}");
    Ok(without)
}

#[test]
fn a_converted_cell_without_positions_names_its_nodes() -> Result<(), Failure> {
    let losses = markdown("::: list-table\n- - ![a](javascript:x) `<b>`{=html}\n:::\n")?;
    let [denied, degraded] = &losses[..] else {
        return Err(format!("{losses:?}").into());
    };
    assert!(denied.starts_with("destination-denied /children/0/children/0/"));
    assert!(degraded.starts_with("profile-construct-degraded /children/0/children/0/"));
    Ok(())
}

#[test]
fn every_shape_of_a_converted_cell_names_its_nodes_without_positions() -> Result<(), Failure> {
    let image = "![a](javascript:x)";
    for source in [
        format!("::: list-table\n- - {image}\n  - {image}\n- - {image}\n:::\n"),
        format!("::: list-table \"{image} t\"\n- - *{image}* {image}\n:::\n"),
        format!("::: list-table\n- - a\n\n    - {image}\n    - b {image}\n  - > {image}\n:::\n"),
        format!("::: list-table\n- - a\n\n    ```\n    c\n    ```\n\n    {image}\n:::\n"),
        format!("::: list-table\n- - a\n\n    |= a |\n    | {image} |\n:::\n"),
        format!(":::: list-table\n- - x\n\n    ::: list-table\n    - - {image}\n    :::\n::::\n"),
        format!("::: list-table {{header-rows=1}}\n- - {image}\n  - <\n- - ^\n  - {image}\n:::\n"),
    ] {
        let losses = markdown(&source)?;
        let code = "destination-denied ";
        let mut paths: Vec<_> = losses.iter().filter_map(|l| l.strip_prefix(code)).collect();
        paths.sort_unstable();
        paths.dedup();
        assert!(
            paths.iter().all(|path| path.len() > 1),
            "{source}{losses:?}"
        );
        let images = source.matches(image).count();
        assert_eq!(paths.len(), images, "{source}{losses:?}");
    }
    Ok(())
}

fn without_positions(node: &mut Value) {
    match node {
        Value::Array(items) => items.iter_mut().for_each(without_positions),
        Value::Object(map) => {
            map.remove("pos");
            map.values_mut().for_each(without_positions);
        }
        _ => {}
    }
}

/// The losses of the standard list table and details in HTML, the same with and without positions.
fn article(source: &str) -> Result<Vec<String>, Failure> {
    let extensions = ["carve.listTable", "carve.details"];
    let [with, without] = [true, false].map(|positions| {
        let parse =
            json!({"call": "parse", "source": source, "options": {"extensions": extensions}});
        let mut tree = call(&parse)?["tree"].take();
        if !positions {
            without_positions(&mut tree);
        }
        let reply = call(
            &json!({"call": "renderWithDiagnostics", "tree": tree, "options": {
            "extensions": extensions, "profile": "article",
            "renderers": {"carve.listTable": "standard", "carve.details": "standard"}}}),
        )?;
        let entries = reply["diagnostics"].as_array().ok_or("no record")?;
        let losses = entries.iter().map(|entry| {
            let field = |key: &str| entry[key].as_str().unwrap_or("-").to_string();
            format!("{} {}", field("code"), field("path"))
        });
        Ok::<Vec<String>, Failure>(losses.collect())
    });
    let without = without?;
    assert_eq!(without, with?, "{source}");
    Ok(without)
}

#[test]
fn equal_content_without_positions_is_found_at_its_own_place() -> Result<(), Failure> {
    let raw = "`<i>`{=html}";
    let losses = article(&format!(
        "::: list-table\n- - {raw}\n  - ::: details \"{raw}\"\n    b\n    :::\n:::\n"
    ))?;
    let cells =
        "profile-construct-degraded /children/0/slots/rows/0/children/0/children/0/children";
    assert_eq!(
        losses,
        [
            format!("{cells}/0/children/0/children/0"),
            format!("{cells}/1/children/0/slots/title/0"),
        ]
    );
    // Beside content without a loss: a cell of two blocks is returned block by block.
    article(&format!(
        "::: list-table\n- - {raw}\n  - x\n\n    y\n  - {raw}\n  - x\n:::\n"
    ))?;
    // carve-rs#6188: one block of the first cell equals the whole second cell.
    let losses = article(&format!(
        "::: list-table\n- - first\n\n    {raw}\n  - {raw}\n:::\n"
    ))?;
    assert_eq!(
        losses,
        [
            format!("{cells}/0/children/1/children/0"),
            format!("{cells}/1/children/0/children/0"),
        ]
    );
    for cells in [
        "- - a\n\n    RAW\n\n    b RAW\n  - RAW\n",
        "- - RAW\n\n    b\n  - RAW\n  - a\n\n    RAW\n",
        "- - RAW\n\n    RAW\n  - RAW\n",
        "- - RAW\n  - a\n\n    RAW\n- - RAW\n",
    ] {
        let losses = article(&format!(
            "::: list-table\n{}:::\n",
            cells.replace("RAW", raw)
        ))?;
        assert_eq!(losses.len(), cells.matches("RAW").count(), "{losses:?}");
    }
    // Behind content without a loss, and behind a whole slot that holds the same content.
    article(&format!(
        "::: list-table\n- - a\n  - {raw}\n  - a\n- - {raw}\n  - a {raw}\n  - {raw}\n:::\n"
    ))?;
    article(&format!(
        "::: list-table\n- - ::: details \"{raw}\"\n    {raw}\n    :::\n  - {raw}\n:::\n"
    ))?;
    Ok(())
}

/// The standard tabs give all titles before the first body.
#[test]
fn equal_content_behind_a_title_that_comes_first_is_found() -> Result<(), Failure> {
    let raw = |value: &str| json!([{"type": "raw_inline", "format": "html", "value": value}]);
    let paragraph = json!({"type": "paragraph", "children": raw("<i>")});
    let tab = |body: &Value| {
        json!({"type": "block_extension", "name": "carve.tab", "version": "1", "children": [],
            "slots": {"title": raw("<b>"), "body": [body]}, "fallback": []})
    };
    let tabs = [
        tab(&paragraph),
        tab(&json!({"type": "block_quote", "children": [paragraph]})),
    ];
    let tree = json!({"type": "document", "astVersion": "3.0", "extensions": [
        {"name": "carve.tab", "version": "1", "required": false, "slots": ["title", "body"]},
        {"name": "carve.tabs", "version": "1", "required": false, "slots": ["tabs"]}
    ], "children": [{"type": "block_extension", "name": "carve.tabs", "version": "1",
        "children": [], "slots": {"tabs": tabs}, "fallback": []}]});
    let reply = call(
        &json!({"call": "renderWithDiagnostics", "tree": tree, "options": {
        "extensions": ["carve.tabs"], "renderers": {"carve.tabs": "standard"},
        "profile": "article"}}),
    )?;
    let losses = reply["diagnostics"].as_array().ok_or("no record")?;
    let paths = losses.iter().filter_map(|loss| loss["path"].as_str());
    let paths: Vec<&str> = paths.filter(|path| path.contains("/body/")).collect();
    let tabs = "/children/0/slots/tabs";
    assert_eq!(
        paths,
        [
            format!("{tabs}/0/slots/body/0/children/0"),
            format!("{tabs}/1/slots/body/0/children/0/children/0"),
        ]
    );
    Ok(())
}

/// Returns the content of each paragraph on its own.
struct Lines;

impl Lines {
    fn add(mut out: Element, node: &Node, cx: &RenderContext<'_>) -> Element {
        match node {
            Node::Paragraph(paragraph) => out.with_child(cx.inlines(&*paragraph.children)),
            Node::BlockQuote(quote) => {
                for child in &*quote.children {
                    out = Self::add(out, child, cx);
                }
                out
            }
            _ => out,
        }
    }
}

impl Renderer for Lines {
    fn render(&self, node: &Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
        let Node::BlockExtension(node) = node else {
            return Err(Error::option("lines", "not a block extension"));
        };
        let out = Element::new("div");
        let out = node
            .children
            .iter()
            .fold(out, |out, n| Self::add(out, n, cx));
        Ok(out.into())
    }
}

fn lines(children: &Value) -> Result<Vec<String>, Failure> {
    let tree = json!({"type": "document", "astVersion": "3.0",
        "extensions": [{"name": "ex.lines", "version": "1", "required": false, "slots": []}],
        "children": [{"type": "block_extension", "name": "ex.lines", "version": "1",
            "children": children, "fallback": []}]});
    let mut host = Carve::new();
    host.register_extension(
        Extension::new(ExtensionDeclaration::new("ex.lines", "1"))
            .with_renderer(Channel::Interactive, Lines),
    )?;
    let tree = api::decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
    let losses = host.render_tree_with_diagnostics(&tree, &RenderOptions::default())?;
    let paths = losses.diagnostics.into_iter().filter_map(|loss| loss.path);
    Ok(paths.collect())
}

#[test]
fn equal_content_of_a_host_renderer_is_found_in_its_order() -> Result<(), Failure> {
    let link = |value: &str| {
        json!([{"type": "link", "href": "javascript:x",
            "children": [{"type": "text", "value": value}]}])
    };
    let paragraph = |value: &str| json!({"type": "paragraph", "children": link(value)});
    let quote = json!({"type": "block_quote", "children": [paragraph("a")]});
    let losses = lines(&json!([paragraph("a"), quote]))?;
    let paths = |at: &str| format!("/children/0/children/{at}/children/0/href");
    assert_eq!(losses, [paths("0"), paths("1/children/0")]);
    // The renderer leaves the heading out.
    let heading = json!({"type": "heading", "level": 1, "children": link("a")});
    let losses = lines(&json!([heading, paragraph("b"), quote]))?;
    assert_eq!(losses, [paths("1"), paths("2/children/0")]);
    Ok(())
}
