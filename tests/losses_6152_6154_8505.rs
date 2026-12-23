//! Which losses a call reports, where and in what order: C2-H-205, C2-X-036, C2-X-049, C2-W-117.

use carve::api;
use serde_json::{Value, json};

/// The output of the call and its losses as `code path`.
fn call(request: &Value) -> (String, Vec<String>) {
    let reply: Value = serde_json::from_str(&api::json::call(&request.to_string())).unwrap();
    let ok = &reply["ok"];
    let output = ["html", "output", "source"]
        .iter()
        .find_map(|key| ok[key].as_str())
        .unwrap_or_else(|| panic!("{reply}"));
    let losses = ok["diagnostics"].as_array().into_iter().flatten();
    let losses = losses
        .filter(|entry| entry["channel"] != "parse")
        .map(|entry| {
            let path = entry["path"].as_str().unwrap_or("-");
            format!("{} {path}", entry["code"].as_str().unwrap())
        });
    (output.to_string(), losses.collect())
}

fn article(source: &str, extension: &str) -> (String, Vec<String>) {
    call(
        &json!({"call": "renderWithDiagnostics", "source": source, "options": {
        "extensions": [extension], "renderers": {extension: "standard"}, "profile": "article"}}),
    )
}

fn markdown(source: &str) -> Vec<String> {
    let tree = api::parse(source, &api::ParseOptions::default()).unwrap();
    let mut options = carve::export::ExportOptions::default();
    options.profile = carve::api::Profile::Article;
    let written = carve::export::to_markdown(&tree, &options).unwrap();
    let losses = written.diagnostics.iter();
    losses
        .map(|loss| format!("{} {}", loss.code, loss.path.as_deref().unwrap_or("-")))
        .collect()
}

fn paragraph(children: &Value) -> Value {
    json!({"type": "document", "astVersion": "3.0", "extensions": [
        {"name": "carve.cite", "version": "1", "required": false, "slots": []},
        {"name": "carve.wiki", "version": "1", "required": false, "slots": []}
    ], "children": [{"type": "paragraph", "children": children}]})
}

fn write(children: &Value, extensions: &[&str]) -> (String, Vec<String>) {
    call(
        &json!({"call": "writeWithDiagnostics", "tree": paragraph(children),
        "options": {"extensions": extensions}}),
    )
}

#[test]
fn returned_tab_bodies_stand_in_their_slots() {
    let source = ":::: tabs\n::: tab \"T `<i>`{=html}\"\na `<b>`{=html}\n:::\n::: tab \"Two\"\n\
        a `<b>`{=html}\n:::\n::::\n";
    let tabs = "profile-construct-degraded /children/0/slots/tabs";
    assert_eq!(
        article(source, "carve.tabs").1,
        [
            format!("{tabs}/0/slots/title/1"),
            format!("{tabs}/0/slots/body/0/children/1"),
            format!("{tabs}/1/slots/body/0/children/1"),
        ]
    );
}

/// Without positions only the list tells which of two equal nodes was returned.
#[test]
fn equal_nodes_without_positions_keep_their_slots() {
    let list = |value: &str| {
        json!([{"type": "text", "value": value},
            {"type": "raw_inline", "format": "html", "value": "<i>"}])
    };
    for text in ["b", "t"] {
        let body = json!([{"type": "paragraph", "children": list(text)}]);
        let tree = json!({"type": "document", "astVersion": "3.0", "extensions": [
        {"name": "carve.details", "version": "1", "required": false, "slots": ["title", "body"]}
    ], "children": [{"type": "block_extension", "name": "carve.details", "version": "1",
        "children": [], "slots": {"title": list("t"), "body": body}, "fallback": body}]});
        let losses = call(
            &json!({"call": "renderWithDiagnostics", "tree": tree, "options": {
        "extensions": ["carve.details"], "renderers": {"carve.details": "standard"},
        "profile": "article"}}),
        )
        .1;
        let slots = "profile-construct-degraded /children/0/slots";
        assert_eq!(
            losses,
            [
                format!("{slots}/title/1"),
                format!("{slots}/body/0/children/1")
            ]
        );
    }
}

/// CC-8437.
#[test]
fn a_loss_in_returned_content_names_the_node_it_was_returned_from() {
    let (html, losses) = article(
        "::: details \"Test\"\n`<b>hi</b>`{=html}\n:::\n",
        "carve.details",
    );
    assert_eq!(
        html,
        "<details>\n  <summary>Test</summary>\n  <p>&lt;b&gt;hi&lt;/b&gt;</p>\n</details>"
    );
    assert_eq!(
        losses,
        ["profile-construct-degraded /children/0/slots/body/0/children/0"]
    );
}

#[test]
fn returned_content_keeps_the_path_of_each_loss_at_any_depth() {
    let source = "a\n\n:::: details \"T `<i>`{=html}\"\n![a](javascript:x)\n\n::: details \"U\"\n\
        b `<b>`{=html}\n\n- c `<b>`{=html}\n:::\n\n![a](javascript:x)\n::::\n";
    let body = "/children/1/slots/body";
    assert_eq!(
        article(source, "carve.details").1,
        [
            "profile-construct-degraded /children/1/slots/title/1".to_string(),
            format!("destination-denied {body}/0/children/0/src"),
            format!("profile-construct-degraded {body}/1/slots/body/0/children/1"),
            format!(
                "profile-construct-degraded {body}/1/slots/body/1/children/0/children/0/children/1"
            ),
            format!("destination-denied {body}/2/children/0/src"),
        ]
    );
}

#[test]
fn the_markdown_export_reports_losses_in_the_order_it_writes() {
    assert_eq!(
        markdown("![a](javascript:x)\n\n`<i>`{=html}\n"),
        [
            "destination-denied /children/0/children/0",
            "profile-construct-degraded /children/1/children/0",
        ]
    );
    assert_eq!(
        markdown("| a |\n^ cap\n\n`<i>`{=html}\n"),
        [
            "markdown-caption-flattened /children/0",
            "profile-construct-degraded /children/1/children/0",
        ]
    );
}

/// The table made of a list table is not in the tree, so its caption loss has no path but still a place.
#[test]
fn a_converted_list_table_reports_its_losses_in_place() {
    let source = "a `<i>`{=html}\n\n::: list-table \"c `<i>`{=html}\"\n\
        - - b `<i>`{=html} ![a](javascript:x)\n:::\n";
    let cell = "/children/1/children/0/children/0/children/0/children/0/children/0/children";
    assert_eq!(
        markdown(source),
        [
            "profile-construct-degraded /children/0/children/1".to_string(),
            format!("profile-construct-degraded {cell}/1"),
            format!("destination-denied {cell}/3"),
            "markdown-caption-flattened ".to_string(),
            "profile-construct-degraded /children/1/title/1".to_string(),
        ]
    );
}

#[test]
fn a_loss_reported_behind_the_content_of_its_node_stands_there() {
    let tree = api::parse(
        "###### ![a](javascript:x) `<i>`{=html}\n",
        &api::ParseOptions::default(),
    );
    let mut options = carve::export::ExportOptions::default();
    options.profile = api::Profile::Article;
    options.heading_shift = Some(1);
    let written = carve::export::to_markdown(&tree.unwrap(), &options).unwrap();
    let codes: Vec<&str> = written
        .diagnostics
        .iter()
        .map(|l| l.code.as_ref())
        .collect();
    assert_eq!(
        codes,
        [
            "destination-denied",
            "profile-construct-degraded",
            "heading-shift-above-6"
        ]
    );
}

/// The profile leaves nothing of this fallback, so the export writes the children.
#[test]
fn an_emptied_fallback_reports_the_children() {
    let raw = json!([{"type": "raw_block", "format": "html", "value": ""}]);
    let children = json!([{"type": "paragraph", "children": [
        {"type": "raw_inline", "format": "html", "value": "<i>"}]}]);
    let tree = json!({"type": "document", "astVersion": "3.0",
        "extensions": [{"name": "ex.a", "version": "1", "required": false, "slots": []}],
        "children": [{"type": "block_extension", "name": "ex.a", "version": "1",
            "children": children, "fallback": raw}]});
    let tree = api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default()).unwrap();
    let mut options = carve::export::ExportOptions::default();
    options.profile = api::Profile::Article;
    let written = carve::export::to_markdown(&tree, &options).unwrap();
    assert_eq!(written.output, "\\<i>\n");
    let paths = written.diagnostics.iter().map(|l| l.path.as_deref());
    assert!(
        paths
            .flatten()
            .any(|path| path == "/children/0/children/0/children/0"),
        "{:?}",
        written.diagnostics
    );
}

#[test]
fn the_markdown_export_reports_notes_where_it_writes_them() {
    let source = "a[^n]\n\n[^n]: x `<i>`{=html} ![a](javascript:x)\n\n[^u]: `<i>`{=html}\n\n\
        ![a](javascript:x) `<b>`{=html}\n";
    let losses = markdown(source);
    let paths: Vec<&str> = losses
        .iter()
        .filter_map(|loss| loss.split(' ').nth(1))
        .collect();
    assert_eq!(
        paths,
        [
            "/children/3/children/0",
            "/children/3/children/2",
            "/children/1/children/0/children/1",
            "/children/1/children/0/children/3",
        ],
        "{losses:?}"
    );
}

#[test]
fn a_bundle_checks_the_claims_of_each_matcher_it_registers() {
    let cite = json!([{"type": "inline_extension", "name": "carve.cite", "version": "1",
        "children": [], "fallback": [{"type": "text", "value": "wrong"}],
        "source": {"form": "inline", "name": "cite", "body": "a"}}]);
    let mut host = api::Carve::new();
    host.enable_standard(api::StandardExtension::References, false)
        .unwrap();
    let tree = api::decode_tree(
        &paragraph(&cite).to_string(),
        &api::TreeReadOptions::default(),
    );
    let written = host.write_with_diagnostics(&tree.unwrap(), &api::WriteOptions::default());
    assert_eq!(written.unwrap().source, "wrong\n");
    for extension in ["carve.cite", "carve.references"] {
        let lost = "structure-unspellable /children/0/children/0".to_string();
        assert_eq!(
            write(&cite, &[extension]),
            ("wrong\n".to_string(), vec![lost]),
            "{extension}"
        );
    }
}

/// The fallback of a lost extension takes nothing of it, and a fallback that is not written has no loss.
#[test]
fn a_lost_extension_reports_only_itself() {
    let wiki = |fallback: Value, attrs: Option<Value>| {
        let mut node = json!({"type": "inline_extension", "name": "carve.wiki", "version": "1",
            "props": {"target": "a"}, "children": [], "fallback": fallback,
            "source": {"form": "inline", "name": "wiki", "body": "a"}});
        if let Some(attrs) = attrs {
            node["attrs"] = attrs;
        }
        node
    };
    let k = || Some(json!({"classes": ["k"]}));
    let text = |value: &str| json!({"type": "text", "value": value});
    let mut german = text("different");
    german["lang"] = json!("de");
    let matcher = &["carve.wiki"][..];
    for (children, extensions, source, at) in [
        (json!([wiki(json!([text("b")]), k())]), matcher, "b\n", 0),
        (
            json!([{"type": "code", "value": "c"}, wiki(json!([]), k())]),
            matcher,
            "`c`\n",
            1,
        ),
        (
            json!([text("A"), wiki(json!([german]), None), text("B")]),
            &[][..],
            "A:wiki[a]B\n",
            1,
        ),
    ] {
        let lost = format!("structure-unspellable /children/0/children/{at}");
        assert_eq!(
            write(&children, extensions),
            (source.to_string(), vec![lost])
        );
    }
}

#[test]
fn each_converted_list_table_keeps_its_own_losses() {
    let table = "::: list-table\n- - a ![a](javascript:x)\n:::\n";
    let paths = markdown(&format!("{table}\n{table}"));
    let [first, second] = &paths[..] else {
        panic!("{paths:?}")
    };
    assert!(first.starts_with("destination-denied /children/0/"));
    assert!(
        second.starts_with("destination-denied /children/1/"),
        "{paths:?}"
    );
}

#[test]
fn a_made_row_or_cell_reports_its_loss_in_place() {
    let losses = markdown(
        "{header-rows=2}\n::: list-table\n- - a `<b>`{=html}\n  - b\n- - c `<b>`{=html}\n  - d\n:::\n",
    );
    let codes: Vec<_> = losses.iter().map(|l| l.split(' ').next()).collect();
    let (degraded, row) = ("profile-construct-degraded", "table-header-row-demoted");
    assert_eq!(
        codes,
        [Some(degraded), Some(row), Some(degraded)],
        "{losses:?}"
    );
}

#[test]
fn only_a_panel_is_written_behind_its_caption() {
    let table = markdown("::: figure\n|= a |\n| `<b>`{=html} |\n^ c `<i>`{=html}\n:::\n");
    let caption = "/children/0/children/0/caption";
    assert!(!table[0].contains(caption), "{table:?}");
    let panel = markdown("::: figure\n{#a}\n![i](i.png)\n^ c `<i>`{=html}\n:::\n");
    let codes: Vec<_> = panel.iter().map(|l| l.split(' ').next().unwrap()).collect();
    assert_eq!(
        codes[..2],
        ["markdown-caption-flattened", "profile-construct-degraded"],
        "{panel:?}"
    );
}

#[test]
fn a_converted_cell_without_positions_keeps_the_order_of_its_losses() {
    let mut parsing = api::ParseOptions::default();
    parsing.positions = false;
    let source = "::: list-table\n- - a `<b>`{=html} ![a](javascript:x)\n:::\n";
    let tree = api::parse(source, &parsing).unwrap();
    let mut options = carve::export::ExportOptions::default();
    options.profile = api::Profile::Article;
    let written = carve::export::to_markdown(&tree, &options).unwrap();
    let codes: Vec<&str> = written
        .diagnostics
        .iter()
        .map(|l| l.code.as_ref())
        .collect();
    assert_eq!(codes, ["profile-construct-degraded", "destination-denied"]);
}

#[test]
fn a_nested_title_without_positions_is_not_taken_for_the_body() {
    let raw = json!([{"type": "raw_inline", "format": "html", "value": "<i>"}]);
    let body = json!([{"type": "paragraph", "children": raw}]);
    let div = |class: &str, children: &Value| json!({"type": "div", "attrs": {"classes": [class]}, "children": children});
    let mut plain = div("tab", &body);
    plain["title"] = raw.clone();
    let tab = json!({"type": "block_extension", "name": "carve.tab", "version": "1",
        "children": [], "slots": {"title": raw, "body": body}, "fallback": [plain]});
    let tree = json!({"type": "document", "astVersion": "3.0", "extensions": [
        {"name": "carve.tab", "version": "1", "required": false, "slots": ["title", "body"]},
        {"name": "carve.tabs", "version": "1", "required": false, "slots": ["tabs"]}
    ], "children": [{"type": "block_extension", "name": "carve.tabs", "version": "1",
        "children": [], "slots": {"tabs": [tab]}, "fallback": [div("tabs", &json!([plain]))]}]});
    let losses = call(
        &json!({"call": "renderWithDiagnostics", "tree": tree, "options": {
        "extensions": ["carve.tabs"], "renderers": {"carve.tabs": "standard"},
        "profile": "article"}}),
    )
    .1;
    let slots = "profile-construct-degraded /children/0/slots/tabs/0/slots";
    assert_eq!(
        losses,
        [
            format!("{slots}/title/0"),
            format!("{slots}/body/0/children/0")
        ]
    );
}

#[test]
fn an_outer_title_without_positions_is_not_taken_for_a_nested_one() {
    let raw = json!([{"type": "raw_inline", "format": "html", "value": "<i>"}]);
    let text = json!([{"type": "paragraph", "children": [{"type": "text", "value": "b"}]}]);
    let details = |body: &Value| {
        json!({"type": "block_extension", "name": "carve.details", "version": "1",
            "children": [], "slots": {"title": raw, "body": body}, "fallback": text})
    };
    let tree = json!({"type": "document", "astVersion": "3.0", "extensions": [
        {"name": "carve.details", "version": "1", "required": false, "slots": ["title", "body"]}
    ], "children": [details(&json!([details(&text)]))]});
    let losses = call(
        &json!({"call": "renderWithDiagnostics", "tree": tree, "options": {
        "extensions": ["carve.details"], "renderers": {"carve.details": "standard"},
        "profile": "article"}}),
    )
    .1;
    let slots = "profile-construct-degraded /children/0/slots";
    assert_eq!(
        losses,
        [
            format!("{slots}/title/0"),
            format!("{slots}/body/0/slots/title/0")
        ]
    );
}

/// Returns the fallback.
struct Fallback;

impl api::Renderer for Fallback {
    fn render(
        &self,
        node: &api::ast::Node,
        cx: &api::RenderContext<'_>,
    ) -> Result<api::Output, api::Error> {
        let api::ast::Node::BlockExtension(ext) = node else {
            panic!("not a block extension");
        };
        Ok(cx.blocks(&*ext.fallback))
    }
}

/// The children equal the fallback, but split its text in another way.
#[test]
fn a_loss_behind_split_text_names_a_node_of_the_tree() {
    let raw = || json!({"type": "raw_inline", "format": "html", "value": "<i>"});
    let text = |value: &str| json!({"type": "text", "value": value});
    let (a, b, ab) = (text("a"), text("b"), text("ab"));
    assert_eq!(
        path_of_fallback_loss(&json!([ab, raw()]), &json!([a, b, raw()])),
        "/children/0/fallback/0/children/2"
    );
    assert_eq!(
        path_of_fallback_loss(&json!([ab, raw(), a, b]), &json!([a, b, raw(), ab])),
        "/children/0/fallback/0/children/2"
    );
}

fn path_of_fallback_loss(children: &Value, fallback: &Value) -> String {
    let mut host = api::Carve::new();
    host.register_extension(
        api::Extension::new(api::ExtensionDeclaration::new("ex.split", "1"))
            .with_renderer(api::Channel::Interactive, Fallback),
    )
    .unwrap();
    let tree = json!({"type": "document", "astVersion": "3.0",
        "extensions": [{"name": "ex.split", "version": "1", "required": false, "slots": []}],
        "children": [{"type": "block_extension", "name": "ex.split", "version": "1",
            "children": [{"type": "paragraph", "children": children}],
            "fallback": [{"type": "paragraph", "children": fallback}]}]});
    let tree = api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default()).unwrap();
    let mut options = api::RenderOptions::default();
    options.profile = api::Profile::Article;
    let rendered = host.render_tree_with_diagnostics(&tree, &options).unwrap();
    let [loss] = &rendered.diagnostics[..] else {
        panic!("{:?}", rendered.diagnostics)
    };
    loss.path.clone().unwrap_or_default()
}

/// Returns the content of the paragraph in the fallback with another image source.
struct Changed;

impl api::Renderer for Changed {
    fn render(
        &self,
        node: &api::ast::Node,
        cx: &api::RenderContext<'_>,
    ) -> Result<api::Output, api::Error> {
        let api::ast::Node::BlockExtension(ext) = node else {
            panic!("not a block extension");
        };
        let Some(api::ast::Node::Paragraph(paragraph)) = ext.fallback.first() else {
            panic!("not a paragraph");
        };
        let mut children = paragraph.children.to_vec();
        for child in &mut children {
            if let api::ast::Node::Image(image) = child {
                image.src = Some("javascript:x".into());
            }
        }
        Ok(cx.inlines(&*children))
    }
}

/// The paragraph and the image have the same offsets.
#[test]
fn a_changed_node_is_found_by_its_type_and_position() {
    let mut host = api::Carve::new();
    host.register_extension(
        api::Extension::new(api::ExtensionDeclaration::new("ex.changed", "1"))
            .with_renderer(api::Channel::Interactive, Changed),
    )
    .unwrap();
    let request = json!({"call": "parse", "source": "![a](b)\n"}).to_string();
    let parsed: Value = serde_json::from_str(&api::json::call(&request)).unwrap();
    let mut tree = parsed["ok"]["tree"].clone();
    let paragraph = tree["children"][0].clone();
    tree["extensions"] =
        json!([{"name": "ex.changed", "version": "1", "required": false, "slots": []}]);
    tree["children"] = json!([{"type": "block_extension", "name": "ex.changed", "version": "1",
        "children": [], "fallback": [paragraph]}]);
    let tree = api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default()).unwrap();
    let options = api::RenderOptions::default();
    let rendered = host.render_tree_with_diagnostics(&tree, &options).unwrap();
    let paths: Vec<_> = rendered
        .diagnostics
        .iter()
        .map(|l| l.path.as_deref())
        .collect();
    assert_eq!(paths, [Some("/children/0/fallback/0/children/0/src")]);
}
