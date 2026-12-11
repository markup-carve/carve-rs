//! C2-X-082: a claimed fence retains the core figure and its caption.

use carve::api::extensions::{self, FencedRenderOptions, PresetOptions};
use carve::api::{self, Carve, ParseOptions, RenderOptions, WriteOptions};
use carve::options::Profile;
use serde_json::{Value, json};

const MERMAID: &str = "{#f .w}\n```mermaid\nA --> B\n```\n^ Figure #: A *diagram*\n\nSee </#f>.\n";

fn render(source: &str, name: &str, renderer: bool) -> String {
    let mut renderers = serde_json::Map::new();
    if renderer {
        renderers.insert(name.into(), "standard".into());
    }
    let request = json!({"call":"render", "source":source, "options":{
        "extensions":[name], "renderers":renderers}});
    let result: Value =
        serde_json::from_str(&carve::api::json::call(&request.to_string())).unwrap();
    result["ok"]["html"]
        .as_str()
        .unwrap_or_else(|| panic!("{result}"))
        .to_string()
}

fn quote_lines(source: &str, prefix: &str) -> String {
    let mut quoted = String::new();
    for line in source.lines() {
        quoted.push_str(prefix);
        quoted.push_str(line);
        quoted.push('\n');
    }
    quoted
}

#[test]
fn a_claimed_mermaid_fence_keeps_figure_caption_and_reference() {
    assert_eq!(
        render(MERMAID, "carve.fencedRender.mermaid", true),
        "<figure id=\"f\" class=\"w\">\n  <pre class=\"mermaid\" role=\"img\" aria-label=\"mermaid\">A --> B</pre>\n  <figcaption>Figure 1: A <strong>diagram</strong></figcaption>\n</figure>\n<p>See <a href=\"#f\">Figure 1</a>.</p>"
    );
}

#[test]
fn captioned_fences_keep_the_core_fallback_without_a_renderer() {
    assert_eq!(
        render(MERMAID, "carve.fencedRender.mermaid", false),
        "<figure id=\"f\" class=\"w\">\n  <pre><code class=\"language-mermaid\">A --&gt; B\n</code></pre>\n  <figcaption>Figure 1: A <strong>diagram</strong></figcaption>\n</figure>\n<p>See <a href=\"#f\">Figure 1</a>.</p>"
    );
}

#[test]
fn other_fence_claims_keep_the_same_figure() {
    for (language, name, element) in [
        ("chart", "carve.fencedRender.chart", "<div class=\"chart\""),
        ("math", "carve.mathBlock", "<div class=\"math display\""),
    ] {
        let source = format!("{{#f .w}}\n```{language}\nx\n```\n^ cap\n");
        let output = render(&source, name, true);
        assert!(
            output.starts_with("<figure id=\"f\" class=\"w\">\n  "),
            "{output}"
        );
        assert!(output.contains(element), "{output}");
        assert!(
            output.ends_with("  <figcaption>cap</figcaption>\n</figure>"),
            "{output}"
        );
    }
}

#[test]
fn wrap_in_figure_does_not_add_a_second_figure() {
    let mut carve = Carve::new();
    carve
        .register(
            extensions::fenced_render({
                let mut value = FencedRenderOptions::default();
                value.language = vec!["mermaid".into()];
                value.wrap_in_figure = true;
                value.figure_class = Some("diagram-shell".into());
                value
            })
            .unwrap(),
        )
        .unwrap();
    let output = carve.render(MERMAID, &RenderOptions::default()).unwrap();
    assert_eq!(output.matches("<figure").count(), 1, "{output}");
    assert!(output.contains("<figure id=\"f\" class=\"w\">"), "{output}");
    let bare = carve
        .render("```mermaid\nx\n```", &RenderOptions::default())
        .unwrap();
    assert!(bare.contains("<figure class=\"diagram-shell\">"), "{bare}");
}

#[test]
fn the_writer_preserves_the_claimed_fence_and_caption() {
    let mut carve = Carve::new();
    carve
        .register(extensions::mermaid(PresetOptions::default()))
        .unwrap();
    let tree = carve.parse(MERMAID, &ParseOptions::default()).unwrap();
    assert_eq!(
        carve.write(&tree, &WriteOptions::default()).unwrap(),
        MERMAID
    );
    assert_eq!(
        Carve::new().write(&tree, &WriteOptions::default()).unwrap(),
        MERMAID
    );
}

#[test]
fn image_fence_keeps_alt_on_the_image_and_figure_classes_outside() {
    let source = "{#i alt=\"Alt\" .border}\n```img\n<svg xmlns=\"http://www.w3.org/2000/svg\"/>\n```\n^ cap\n";
    let output = render(source, "carve.imgFence.img", true);
    assert!(
        output.starts_with("<figure id=\"i\" class=\"border\">\n  <img src=\"data:image/svg+xml,"),
        "{output}"
    );
    assert!(output.contains(" alt=\"Alt\">"), "{output}");
    assert!(
        output.ends_with("  <figcaption>cap</figcaption>\n</figure>"),
        "{output}"
    );
}

#[test]
fn claimed_image_keeps_sizing_on_the_figure() {
    let source = "{#i width=64 height=32 alt=Icon}\n```img\n<svg xmlns=\"http://www.w3.org/2000/svg\"/>\n```\n^ cap\n";
    let output = render(source, "carve.imgFence.img", true);
    let figure = output.lines().next().unwrap();
    let image = output.lines().find(|line| line.contains("<img ")).unwrap();
    assert!(figure.contains("width=\"64\""), "{output}");
    assert!(figure.contains("height=\"32\""), "{output}");
    assert!(!image.contains("width=\"64\""), "{output}");
    assert!(image.contains("alt=\"Icon\""), "{output}");
}

#[test]
fn claimed_mermaid_keeps_authored_accessible_name_on_figure() {
    let source = "{aria-label=Custom}\n```mermaid\nx\n```\n^ cap\n";
    let output = render(source, "carve.fencedRender.mermaid", true);
    assert!(
        output
            .lines()
            .next()
            .unwrap()
            .contains("aria-label=\"Custom\""),
        "{output}"
    );
    assert!(
        output
            .lines()
            .nth(1)
            .unwrap()
            .contains("aria-label=\"mermaid\""),
        "{output}"
    );
}

#[test]
fn claimed_fence_keeps_caption_language_and_direction_on_figure() {
    let source = "{lang=fr dir=rtl aria-label=Custom}\n```mermaid\nx\n```\n^ légende\n";
    let output = render(source, "carve.fencedRender.mermaid", true);
    let figure = output.lines().next().unwrap();
    let inner = output.lines().nth(1).unwrap();
    assert!(figure.contains("lang=\"fr\""), "{output}");
    assert!(figure.contains("dir=\"rtl\""), "{output}");
    assert!(!inner.contains("lang=\"fr\""), "{output}");
    assert!(!inner.contains("dir=\"rtl\""), "{output}");
    assert!(figure.contains("aria-label=\"Custom\""), "{output}");
    assert!(inner.contains("aria-label=\"mermaid\""), "{output}");
}

#[test]
fn profile_degrades_other_extensions_from_their_children() {
    let tree = api::decode_tree(
        &json!({"type":"document","astVersion":"3.0",
            "extensions":[{"name":"sample.custom","version":"1","required":false,"slots":[]}],
            "children":[{"type":"block_extension","name":"sample.custom","version":"1",
                "children":[{"type":"paragraph","children":[{"type":"text","value":"Semantic"}]}],
                "fallback":[{"type":"code_block","value":"Fallback","syntax":"txt",
                    "caption":{"type":"caption","children":[{"type":"paragraph","children":[
                        {"type":"text","value":"Fallback caption"}]}]}}]}]})
        .to_string(),
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    let options = {
        let mut value = RenderOptions::default();
        value.profile = Profile::Comment;
        value
    };
    let output = Carve::new().render_tree(&tree, &options).unwrap();
    assert!(output.contains("Semantic"), "{output}");
    assert!(!output.contains("Fallback"), "{output}");
}

#[test]
fn a_failed_image_renderer_keeps_the_core_figure_without_a_div() {
    let source = "{#i .border}\n```img\nnot svg\n```\n^ cap\n";
    let output = render(source, "carve.imgFence.img", true);
    assert!(
        output.starts_with("<figure id=\"i\" class=\"border\">\n  <pre>"),
        "{output}"
    );
    assert!(
        output.ends_with("  <figcaption>cap</figcaption>\n</figure>"),
        "{output}"
    );
    assert!(!output.contains("<div"), "{output}");
}

#[test]
fn callouts_transform_keeps_a_fence_caption_and_its_reference() {
    let source = "{#f}\n```js\nlet x = 1 <1>\n```\n^ Figure #: Code\n\nSee </#f>.\n";
    let output = render(source, "carve.codeCallouts", true);
    assert!(
        output.starts_with("<figure id=\"f\">\n  <pre><code class=\"language-js\">"),
        "{output}"
    );
    assert!(
        output.contains("<figcaption>Figure 1: Code</figcaption>"),
        "{output}"
    );
    assert!(
        output.ends_with("<p>See <a href=\"#f\">Figure 1</a>.</p>"),
        "{output}"
    );
}

#[test]
fn format_keeps_a_claimed_fence_caption() {
    let request = json!({"call":"format", "source":MERMAID,
        "options":{"extensions":["carve.fencedRender.mermaid"]}});
    let result: Value =
        serde_json::from_str(&carve::api::json::call(&request.to_string())).unwrap();
    assert_eq!(result["ok"]["source"], MERMAID, "{result}");
}

#[test]
fn format_uses_an_already_registered_claiming_extension() {
    let mut carve = Carve::new();
    carve
        .register(extensions::mermaid(PresetOptions::default()))
        .unwrap();
    let options = {
        let mut value = carve::api::FormatOptions::default();
        value.extensions = vec![
            "carve.fencedRender.mermaid"
                .parse()
                .expect("catalog extension"),
        ];
        value
    };
    assert_eq!(carve.format(MERMAID, &options).unwrap(), MERMAID);
}

#[test]
fn format_accepts_each_standard_extension_name() {
    let rows: Value =
        serde_json::from_str(include_str!("../../spec-data/extensions.json")).unwrap();
    for row in rows["extensions"].as_array().unwrap() {
        let name = row["name"].as_str().unwrap();
        let request = json!({"call":"format", "source":"a\n",
            "options":{"extensions":[name]}});
        let result: Value =
            serde_json::from_str(&carve::api::json::call(&request.to_string())).unwrap();
        assert_eq!(result["ok"]["source"], "a\n", "{name}: {result}");
    }
}

#[test]
fn a_tab_member_cannot_request_a_standalone_renderer() {
    let request = json!({"call":"render","source":"x","options":{
        "extensions":["carve.tab"],"renderers":{"carve.tab":"standard"}}});
    let result: Value =
        serde_json::from_str(&carve::api::json::call(&request.to_string())).unwrap();
    assert_eq!(result["error"]["name"], "CarveOptionError", "{result}");
}

#[test]
fn claimed_fence_caption_family_variants() {
    let languages = [
        ("mermaid", "carve.fencedRender.mermaid"),
        ("d2", "carve.fencedRender.d2"),
        ("chart", "carve.fencedRender.chart"),
        ("math", "carve.mathBlock"),
    ];
    let attrs = ["", "{#v}\n", "{.border}\n", "{#v .border}\n"];
    let captions = ["plain", "A *strong*", "B /emphasis/", "C `code`"];
    let siblings = [
        ("", ""),
        ("Before.\n\n", ""),
        ("", "\nAfter."),
        ("Before.\n\n", "\nAfter."),
    ];
    let mut checked = 0;
    for (language, name) in languages {
        for attrs in attrs {
            for caption in captions {
                for (before, after) in siblings {
                    let fence = format!("{attrs}```{language}\nx\n```\n^ {caption}\n");
                    for container in 0..4 {
                        let inside = match container {
                            0 => fence.clone(),
                            1 => quote_lines(&fence, "> "),
                            2 => format!("::: figure\n{fence}:::\n"),
                            _ => quote_lines(&fence, "> > "),
                        };
                        let source = format!("{before}{inside}{after}\n");
                        let output = render(&source, name, true);
                        assert_eq!(
                            output.matches("<figcaption>").count(),
                            1,
                            "{source}\n{output}"
                        );
                        assert!(output.contains("<figure"), "{source}\n{output}");
                        assert!(output.contains(&caption[..1]), "{source}\n{output}");
                        checked += 1;
                    }
                }
            }
        }
    }
    assert_eq!(checked, 1024);
}

#[test]
fn source_lines_mark_the_fence_markup_inside_its_figure() {
    let request = json!({"call":"render", "source":MERMAID, "options":{
        "extensions":["carve.fencedRender.mermaid"],
        "renderers":{"carve.fencedRender.mermaid":"standard"},
        "sourceLines":true}});
    let result: Value =
        serde_json::from_str(&carve::api::json::call(&request.to_string())).unwrap();
    let output = result["ok"]["html"]
        .as_str()
        .unwrap_or_else(|| panic!("{result}"));
    assert!(
        output.contains("<figure id=\"f\" class=\"w\" data-source-line=\"1\">"),
        "{output}"
    );
    assert!(
        output.contains("aria-label=\"mermaid\" data-source-line=\"2\">"),
        "{output}"
    );
}

#[test]
fn a_claimed_fence_inside_a_group_is_a_panel() {
    let source = "::: figure\n{#p}\n```math\ny\n```\n^ one\n:::\n^ Figure #: all\n\n</#p>\n";
    let output = render(source, "carve.mathBlock", true);
    assert!(
        output.contains("<figure id=\"p\" class=\"carve-figure-panel\">"),
        "{output}"
    );
    assert!(output.contains("<figcaption>one</figcaption>"), "{output}");
    assert!(
        output.contains("<figcaption>Figure 1: all</figcaption>"),
        "{output}"
    );
    assert!(output.contains("<a href=\"#p\">Figure 1a</a>"), "{output}");
}
