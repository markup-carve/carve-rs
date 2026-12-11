//! carve-js#5775 (test/extension-core-fallback.test.ts): a claimed body that
//! holds an inline extension is claimed, and its fallback holds core content
//! only (C2-X-022).

use carve::api::{self, Carve, ParseOptions, RenderOptions};
use serde_json::{Value, json};

fn host(names: &[&str], renderer: bool) -> Carve {
    let mut carve = Carve::new();
    for name in names {
        carve
            .enable_standard(
                name.parse().expect("standard extension name"),
                carve::api::StandardOptions::new().with_renderer(renderer),
            )
            .unwrap();
    }
    carve
}

fn without_positions(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(without_positions),
        Value::Object(map) => {
            map.remove("pos");
            map.values_mut().for_each(without_positions);
        }
        _ => {}
    }
}

fn first_block(carve: &Carve, source: &str) -> Value {
    let parsed = carve
        .parse_with_diagnostics(source, &ParseOptions::default())
        .unwrap();
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    api::validate_tree(&parsed.tree, &api::TreeReadOptions::default()).unwrap();
    let mut tree: Value = serde_json::from_str(&api::encode_tree(&parsed.tree)).unwrap();
    without_positions(&mut tree);
    tree["children"][0].take()
}

const SHAPES: &[(&[&str], &str, &str)] = &[
    (
        &["carve.details", "carve.wiki"],
        "::: details \"X\"\nY :wiki[Z].\n:::\n",
        "<details>\n  <summary>X</summary>\n  <p>Y <a href=\"z\" class=\"wikilink\" data-wikilink=\"Z\">Z</a>.</p>\n</details>",
    ),
    (
        &["carve.tabs"],
        ":::: tabs\n::: tab \"A\"\nY :foo[Z].\n:::\n::::\n",
        "<div class=\"tabs\" role=\"group\" aria-label=\"Tabs\"><input type=\"radio\" name=\"tabs-1\" id=\"tabs-1-0\" checked>\
         <label for=\"tabs-1-0\">A</label><div class=\"tab-panel\" role=\"group\" aria-label=\"A\">\
         <p>Y <span class=\"ext-foo\">Z</span>.</p></div></div>",
    ),
    (
        &["carve.spoilerBlock"],
        "::: spoiler\nY :foo[Z].\n:::\n",
        "<details class=\"spoiler\">\n  <summary>Spoiler</summary>\n  <p>Y <span class=\"ext-foo\">Z</span>.</p>\n</details>",
    ),
    (
        &["carve.listTable"],
        "::: list-table\n- - a :foo[Z]\n  - b\n:::\n",
        "<table>\n  <tbody>\n    <tr><td>a <span class=\"ext-foo\">Z</span></td><td>b</td></tr>\n  </tbody>\n</table>",
    ),
];

#[test]
fn a_block_whose_body_holds_an_inline_extension_is_claimed() {
    for (names, source, html) in SHAPES {
        let carve = host(names, true);
        let rendered = carve
            .render_with_diagnostics(*source, &RenderOptions::default())
            .unwrap();
        assert!(
            rendered.diagnostics.is_empty(),
            "{source}: {:?}",
            rendered.diagnostics
        );
        assert_eq!(rendered.html, *html, "{source}");
        let block = first_block(&carve, source);
        assert_eq!(block["type"], "block_extension", "{source}");
        assert!(
            !block["fallback"].to_string().contains("inline_extension"),
            "{source}: {}",
            block["fallback"]
        );
    }
}

#[test]
fn the_claims_without_renderers_keep_a_core_fallback() {
    for (names, source, _) in SHAPES {
        let block = first_block(&host(names, false), source);
        assert_eq!(block["type"], "block_extension", "{source}");
        assert!(
            !block["fallback"].to_string().contains("inline_extension"),
            "{source}: {}",
            block["fallback"]
        );
    }
}

#[test]
fn an_unqualified_inline_extension_in_the_fallback_is_its_core_span() {
    let block = first_block(
        &host(&["carve.details"], true),
        "::: details \"X\"\nY :foo[Z]{#i .c}.\n:::\n",
    );
    assert_eq!(block["type"], "block_extension");
    assert_eq!(
        block["fallback"][1],
        json!({"type": "paragraph", "children": [
            {"type": "text", "value": "Y "},
            {"type": "span", "attrs": {"id": "i", "classes": ["ext-foo", "c"]},
             "children": [{"type": "text", "value": "Z"}]},
            {"type": "text", "value": "."}]})
    );
    assert_eq!(
        block["slots"]["body"][0]["children"][1]["type"],
        "inline_extension"
    );
}

#[test]
fn details_around_tabs_keeps_a_core_fallback_with_and_without_renderers() {
    let source = "::::: details \"X\"\n:::: tabs\n::: tab \"A\"\nBody.\n:::\n::::\n:::::\n";
    let fallback = json!([
        {"type": "paragraph", "children": [
            {"type": "strong", "children": [{"type": "text", "value": "X"}]}
        ]},
        {"type": "div", "attrs": {"classes": ["tabs"]}, "children": [
            {"type": "div", "attrs": {"classes": ["tab"]},
             "title": [{"type": "text", "value": "A"}],
             "children": [{"type": "paragraph", "children": [
                 {"type": "text", "value": "Body."}
             ]}]}
        ]}
    ]);
    let html_without = "<p><strong>X</strong></p>\n<div class=\"tabs\">\n  <div class=\"tab\">\n    <p class=\"admonition-title\">A</p>\n    <p>Body.</p>\n  </div>\n</div>";
    let html_with = "<details>\n  <summary>X</summary>\n  <div class=\"tabs\" role=\"group\" aria-label=\"Tabs\"><input type=\"radio\" name=\"tabs-1\" id=\"tabs-1-0\" checked><label for=\"tabs-1-0\">A</label><div class=\"tab-panel\" role=\"group\" aria-label=\"A\"><p>Body.</p></div></div>\n</details>";
    for (renderer, html) in [(false, html_without), (true, html_with)] {
        let carve = host(&["carve.details", "carve.tabs"], renderer);
        let block = first_block(&carve, source);
        assert_eq!(block["type"], "block_extension");
        assert_eq!(block["name"], "carve.details");
        assert_eq!(block["slots"]["body"][0]["name"], "carve.tabs");
        assert_eq!(block["fallback"], fallback, "renderer: {renderer}");
        assert_eq!(
            carve.render(source, &RenderOptions::default()).unwrap(),
            html
        );
    }
}
