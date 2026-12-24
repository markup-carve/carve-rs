//! C2-H-165 and C2-X-032 use the fallback when the profile excludes a block.
use carve::api::json::call;

#[test]
fn degraded_tabs_keep_title_and_body_in_order() {
    let output = call(
        r#"{"call":"renderWithDiagnostics","source":":::: tabs\n::: tab \"One\"\nBody\n:::\n::::","options":{"profile":"comment","extensions":["carve.tabs"]}}"#,
    );
    assert!(
        output.contains(r#""html":"<p>One</p>\n<p>Body</p>""#),
        "{output}"
    );
    assert_eq!(output.matches("profile-construct-degraded").count(), 1);
}

#[test]
fn refused_block_extensions_write_their_fallback() {
    for profile in ["minimal", "comment"] {
        for (name, source, html) in [
            (
                "details",
                r#"::: details \"T\"\nx\n:::"#,
                r"<p>T</p>\n<p>x</p>",
            ),
            (
                "spoiler",
                r#"::: spoiler \"T\"\nx\n:::"#,
                r"<p>T</p>\n<p>x</p>",
            ),
            (
                "codeGroup",
                r"::: code-group\n```js\nq\n```\n```php\nr\n```\n:::",
                r"<p>q</p>\n<p>r</p>",
            ),
            (
                "tabs",
                r#":::: tabs\n::: tab \"One\"\nBody\n:::\n::::"#,
                r"<p>One</p>\n<p>Body</p>",
            ),
        ] {
            let output = call(&format!(
                r#"{{"call":"renderWithDiagnostics","source":"{source}","options":{{"profile":"{profile}","extensions":["carve.{name}"]}}}}"#
            ));
            assert!(output.contains(&format!(r#""html":"{html}""#)), "{output}");
            assert_eq!(output.matches("profile-construct-degraded").count(), 1);
            assert!(output.contains(r#""path":"/children/0""#), "{output}");
        }
    }
}

#[test]
fn empty_fallback_keeps_the_inner_blank_line() {
    let output = call(
        r#"{"call":"render","source":"{x}\n:::details","options":{"extensions":["carve.details"]}}"#,
    );
    assert!(
        output.contains(r#""html":"<div x=\"\">\n\n</div>""#),
        "{output}"
    );
}

#[test]
fn fallback_fence_uses_core_figure_attributes() {
    let output = call(
        r#"{"call":"render","source":"{alt}\n```img\n```\n^ x","options":{"extensions":["carve.imgFence.img"]}}"#,
    );
    assert!(output.contains(r#""html":"<figure alt=\"\">\n  <pre><code class=\"language-img\"></code></pre>\n  <figcaption>x</figcaption>\n</figure>""#), "{output}");
}

#[test]
fn either_spoiler_name_registers_the_inline_matcher() {
    let output = call(
        r#"{"call":"render","source":":spoiler[]","options":{"extensions":["carve.spoilerBlock"]}}"#,
    );
    assert!(output.contains(r#""html":"<p></p>""#), "{output}");
}

#[test]
fn either_spoiler_name_registers_the_block_matcher() {
    let output = call(
        r#"{"call":"render","source":"::: spoiler\nx\n:::","options":{"extensions":["carve.spoiler"]}}"#,
    );
    assert!(output.contains(r#""html":"<p>x</p>""#), "{output}");
}

#[test]
fn a_tab_before_the_name_keeps_the_div_anonymous() {
    let output = call(
        r#"{"call":"render","source":"::: \tdetails","options":{"extensions":["carve.details"]}}"#,
    );
    assert!(output.contains(r#""html":"<div>\n\n</div>""#), "{output}");
}

#[test]
fn formatter_does_not_promote_a_class_to_a_claimed_name() {
    let output = call(
        r#"{"call":"format","source":"{.details}\n:::","options":{"extensions":["carve.details"]}}"#,
    );
    assert!(
        output.contains(r#""source":"{.details}\n:::\n\n:::\n""#),
        "{output}"
    );
}

#[test]
fn bracketed_extension_content_stays_inline() {
    let output =
        call(r#"{"call":"format","source":":term[ ]","options":{"extensions":["carve.term"]}}"#);
    assert!(output.contains(r#""source":":term[ ]\n""#), "{output}");
}

#[test]
fn quote_marker_in_an_extension_stays_inline() {
    let output =
        call(r#"{"call":"format","source":":term[>]","options":{"extensions":["carve.term"]}}"#);
    assert!(output.contains(r#""source":":term[>]\n""#), "{output}");
}

#[test]
fn abbreviation_boundaries_survive_claimed_inline_readback() {
    for request in [
        r#"{"call":"formatWithDiagnostics","source":"*[A]: B\n*a*:term[A]","options":{"extensions":["carve.term"]}}"#,
        r#"{"call":"formatWithDiagnostics","source":"*[a]: y\n:cite[a]x","options":{"extensions":["carve.cite"]}}"#,
    ] {
        let output = call(request);
        assert!(output.contains(r#""diagnostics":[]"#), "{output}");
    }
}

#[test]
fn an_isolated_citation_may_have_a_plain_fallback_for_an_abbreviation() {
    let output = call(
        r#"{"call":"formatWithDiagnostics","source":"*[A]: B\n*a* :cite[A]","options":{"extensions":["carve.cite"]}}"#,
    );
    assert!(output.contains(r#""diagnostics":[]"#), "{output}");
}

#[test]
fn the_language_of_a_fence_stands_on_the_element_around_its_fallback() {
    let output = call(
        r#"{"call":"render","source":"{:fr}\n```math\na\n```","options":{"extensions":["carve.mathBlock"]}}"#,
    );
    assert!(
        output.contains(
            r#""html":"<div lang=\"fr\">\n  <pre><code class=\"language-math\">a\n</code></pre>\n</div>""#
        ),
        "{output}"
    );
}

#[test]
fn joint_spoiler_matchers_do_not_select_an_unrequested_renderer() {
    let output = call(
        r#"{"call":"renderWithDiagnostics","source":":::spoiler\nx\n:::","options":{"extensions":["carve.spoiler","carve.spoilerBlock"],"renderers":{"carve.spoiler":"standard"}}}"#,
    );
    assert!(output.contains(r#""html":"<p>x</p>""#), "{output}");
    assert!(output.contains("extension-fallback-rendered"), "{output}");
}

#[test]
fn standard_renderers_prefer_the_claimed_language_part() {
    let output = call(
        r#"{"call":"render","source":":spoiler[x]{lang=de :fr}","options":{"extensions":["carve.spoiler"],"renderers":{"carve.spoiler":"standard"}}}"#,
    );
    assert!(
        output.contains(r#""html":"<p><span class=\"spoiler\" lang=\"fr\">x</span></p>""#),
        "{output}"
    );
}

#[test]
fn nested_fallback_keeps_the_document_note_and_link() {
    let report = call(
        r#"{"call":"renderWithDiagnostics","source":":::: details\n::: spoiler\nx[^k] [link][k]\n:::\n::::\n\n[^k]: outer\n\n[k]: /outer","options":{"extensions":["carve.details","carve.spoiler"],"renderers":{"carve.details":"standard"}}}"#,
    );
    assert!(
        report.contains(r##"id=\"fnref1\" href=\"#fn1\""##),
        "{report}"
    );
    assert!(report.contains(r#"href=\"/outer\">link</a>"#), "{report}");
    assert_eq!(report.matches("doc-endnotes").count(), 1);
}

#[test]
fn duplicate_authored_ids_do_not_combine_inline_notes() {
    let report = call(
        r#"{"call":"renderWithDiagnostics","source":"::: details\na^[one]{#z} b^[two]{#z}\n:::","options":{"extensions":["carve.details"],"renderers":{"carve.details":"standard"}}}"#,
    );
    for number in [1, 2] {
        let target = format!(r##"id=\"z\" href=\"#fn{number}\""##);
        assert!(report.contains(&target), "{report}");
    }
    assert_eq!(report.matches("doc-endnotes").count(), 1);
    assert!(report.contains("duplicate-id"));
}

#[test]
fn inline_content_callbacks_resolve_nested_fallback_links_and_notes() {
    let report = call(
        r#"{"call":"renderWithDiagnostics","source":":term[:spoiler[[link][k] x[^n]]]\n\n[k]: /url\n\n[^n]: foot","options":{"extensions":["carve.term","carve.spoilerBlock"],"renderers":{"carve.term":"standard"}}}"#,
    );
    assert!(report.contains(r#"href=\"/url\">link</a>"#), "{report}");
    assert!(
        report.contains(r##"id=\"fnref1\" href=\"#fn1\""##),
        "{report}"
    );
    assert_eq!(report.matches("doc-endnotes").count(), 1);
}

#[test]
fn a_host_code_renderer_writes_a_fence_fallback_inside_the_element_with_its_language() {
    use carve::api::{Carve, StandardExtension};
    let mut host = Carve::new();
    host.enable_standard(StandardExtension::MathBlock, false)
        .expect("enable matcher");
    let mut opts = carve::api::RenderOptions::default();
    opts.code_block_renderer = Some(carve::options::CodeBlockRenderer::new(|request| {
        Some(format!("<pre>{:?}</pre>", request.node.lang.as_deref()))
    }));
    for (source, expected) in [
        (
            "{:fr}\n```math\na\n```",
            "<div lang=\"fr\">\n  <pre>None</pre>\n</div>",
        ),
        ("```math\na\n```", "<pre>None</pre>"),
    ] {
        assert_eq!(host.render(source, &opts).expect("render"), expected);
    }
}

/// C2-X-032: a host renderer may read a nested extension node of its slot
/// itself, whatever its own name is.
#[test]
fn a_host_renderer_reads_resolved_content_of_a_nested_extension() {
    use carve::api::ast::Node;
    use carve::api::{
        Carve, Channel, Error, Extension, ExtensionDeclaration, Output, RenderContext,
        RenderOptions, Renderer,
    };
    struct Direct;
    impl Renderer for Direct {
        fn render(&self, node: &Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
            let Node::InlineExtension(outer) = node else {
                return Err(Error::option("renderer", "not inline"));
            };
            let Some(Node::InlineExtension(inner)) = outer.slot("text").and_then(|s| s.first())
            else {
                return Err(Error::option("renderer", "no nested node"));
            };
            Ok(cx.inlines(inner.slot("text").expect("slot")))
        }
    }
    for name in ["carve.custom", "ex.custom"] {
        let link = serde_json::json!({"type": "link", "key": "k", "namespace": "link",
            "refForm": "shortcut", "children": [{"type": "text", "value": "k"}]});
        let inner = serde_json::json!({"type": "inline_extension", "name": "ex.inner",
            "version": "1", "children": [], "slots": {"text": [link]}, "fallback": []});
        let tree = serde_json::json!({"type": "document", "astVersion": "3.0",
            "extensions": [
                {"name": name, "version": "1", "required": false, "slots": ["text"]},
                {"name": "ex.inner", "version": "1", "required": false, "slots": ["text"]}],
            "children": [
                {"type": "paragraph", "children": [{"type": "inline_extension", "name": name,
                    "version": "1", "children": [], "slots": {"text": [inner]}, "fallback": []}]},
                {"type": "link_reference_definition", "key": "k", "namespace": "link",
                    "href": "/url"}]});
        let tree =
            carve::api::decode_tree(&tree.to_string(), &carve::api::TreeReadOptions::default())
                .expect("tree");
        let mut declaration = ExtensionDeclaration::new(name, "1");
        declaration.slots = vec!["text".into()];
        let mut host = Carve::new();
        host.register_extension(
            Extension::new(declaration).with_renderer(Channel::Interactive, Direct),
        )
        .expect("register");
        let result = host
            .render_tree_with_diagnostics(&tree, &RenderOptions::default())
            .expect("render");
        assert_eq!(result.html, r#"<p><a href="/url">k</a></p>"#, "{name}");
    }
}

#[test]
fn a_tab_body_resolves_the_fallback_of_an_unrendered_extension() {
    let link = serde_json::json!({"type": "link", "key": "k", "namespace": "link",
        "refForm": "shortcut", "children": [{"type": "text", "value": "k"}]});
    let inner = serde_json::json!({"type": "block_extension", "name": "x.other", "version": "1",
        "children": [], "fallback": [{"type": "paragraph", "children": [link]}]});
    let tab = serde_json::json!({"type": "block_extension", "name": "carve.tab", "version": "1",
        "children": [], "fallback": [],
        "slots": {"title": [{"type": "text", "value": "A"}], "body": [inner]}});
    let request = serde_json::json!({"call": "render", "tree": {"type": "document",
        "astVersion": "3.0",
        "extensions": [
            {"name": "carve.tab", "version": "1", "required": false, "slots": ["title", "body"]},
            {"name": "carve.tabs", "version": "1", "required": false, "slots": ["tabs"]},
            {"name": "x.other", "version": "1", "required": false, "slots": []}],
        "children": [
            {"type": "block_extension", "name": "carve.tabs", "version": "1", "children": [],
                "slots": {"tabs": [tab]}, "fallback": []},
            {"type": "link_reference_definition", "key": "k", "namespace": "link",
                "href": "/url"}]},
        "options": {"extensions": ["carve.tabs"], "renderers": {"carve.tabs": "standard"}}});
    let report = call(&request.to_string());
    assert!(
        report.contains(r#"<p><a href=\"/url\">k</a></p>"#),
        "{report}"
    );
}
