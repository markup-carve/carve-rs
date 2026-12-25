//! The standard renderers and the fallbacks keep the attributes, the language and the direction of
//! an extension node (carve#8630, carve#8631, carve#8632, carve-rs#6215).
use serde_json::{Map, Value, json};

/// The HTML and the diagnostic codes of a source or a tree with `extensions`, rendered by those in `renderers`.
fn render(input: &Value, extensions: &[&str], renderers: &[&str], more: &Value) -> (String, Value) {
    let standard: Map<_, _> = renderers
        .iter()
        .map(|name| ((*name).to_string(), json!("standard")))
        .collect();
    let mut options = json!({"extensions": extensions, "renderers": standard});
    for (key, value) in more.as_object().expect("options") {
        options[key] = value.clone();
    }
    let field = if input.is_string() { "source" } else { "tree" };
    let request = json!({"call": "renderWithDiagnostics", field: input, "options": options});
    let reply = carve::api::json::call(&request.to_string());
    let reply: Value = serde_json::from_str(&reply).expect("reply");
    let html = reply["ok"]["html"]
        .as_str()
        .unwrap_or_else(|| panic!("{reply}"));
    let entries = reply["ok"]["diagnostics"].as_array().expect("diagnostics");
    let codes = entries.iter().map(|entry| entry["code"].clone()).collect();
    (html.to_string(), codes)
}

fn standard(source: &str, extension: &str) -> String {
    let (html, codes) = render(&json!(source), &[extension], &[extension], &json!({}));
    assert_eq!(codes, json!([]), "{source}");
    html
}

/// carve#8631 (C2-X-044, C2-H-009).
#[test]
fn a_tab_keeps_its_language() {
    let source = "{:en}\n:::: tabs\n{:fr}\n::: tab \"Titre\"\ncorps\n:::\n::::\n";
    assert_eq!(
        standard(source, "carve.tabs"),
        "<div class=\"tabs\" lang=\"en\" role=\"group\" aria-label=\"Tabs\">\
         <input type=\"radio\" name=\"tabs-1\" id=\"tabs-1-0\" checked>\
         <label for=\"tabs-1-0\" lang=\"fr\">Titre</label>\
         <div class=\"tab-panel\" lang=\"fr\" role=\"group\" aria-label=\"Titre\"><p>corps</p></div></div>"
    );
    let tabs = ["carve.tabs"];
    let (html, _) = render(&json!(source), &tabs, &tabs, &json!({"mode": "static"}));
    assert!(
        html.contains("<section class=\"tabs-panel\" lang=\"fr\">"),
        "{html}"
    );
}

/// carve-rs#6215 (C2-X-022, C2-X-035, C2-H-116).
#[test]
fn a_placement_fallback_holds_core_content() {
    let fallback = json!(["extension-fallback-rendered"]);
    let dropped = json!(["extension-fallback-rendered", "carrier-attribute-dropped"]);
    // The outer and the inner element each report their own key.
    let dropped_twice = json!([
        "extension-fallback-rendered",
        "carrier-attribute-dropped",
        "carrier-attribute-dropped"
    ]);
    for (body, html, codes) in [
        (
            "q :spoiler[*b*]{#s .c lang=de}",
            "<p>q <span id=\"s\" class=\"c\" lang=\"de\"><strong>b</strong></span></p>",
            &fallback,
        ),
        (
            "q :spoiler[*b*]{onclick=x}",
            "<p>q <span><strong>b</strong></span></p>",
            &fallback,
        ),
        (
            "q :spoiler[*b*]{data-marker=x}",
            "<p>q <span><strong>b</strong></span></p>",
            &dropped,
        ),
        ("{#p}\n:index[Z]", "<p id=\"p\"></p>", &fallback),
        (
            "{.c}\n::: details\nd\n:::",
            "<div class=\"c\">\n    <p>d</p>\n  </div>",
            &fallback,
        ),
        (
            "{onclick=x}\n::: details\nd\n:::",
            "<div>\n    <p>d</p>\n  </div>",
            &fallback,
        ),
        (
            "{data-marker=x}\n::: details\nd\n:::",
            "<div>\n    <p>d</p>\n  </div>",
            &dropped,
        ),
        (
            "{data-marker=x}\n::: details\n{DATA-MARKER=y}\nd\n:::",
            "<div>\n    <p>d</p>\n  </div>",
            &dropped_twice,
        ),
        (
            "{#m .c k=v}\n```math\nx\n```\n^ cap",
            "<figure id=\"m\" class=\"c\" k=\"v\">\n    <pre><code class=\"language-math\">x",
            &fallback,
        ),
        // No block can take the reserved key, so the element of the node stays for its report.
        ("{data-marker=x}\n::: details\n:::", "<div>", &dropped),
    ] {
        let source = json!(format!(":::: toc\n{body}\n::::\n\n= H\n"));
        let extensions = [
            "carve.tocPlacement",
            "carve.spoiler",
            "carve.details",
            "carve.index",
            "carve.mathBlock",
        ];
        let result = render(&source, &extensions, &extensions[1..], &json!({}));
        let start = format!("<div class=\"toc\">\n  {html}\n");
        assert!(result.0.starts_with(&start), "{body}: {}", result.0);
        assert_eq!(&result.1, codes, "{body}");
    }
}

#[test]
fn a_callout_list_fallback_holds_core_content() {
    let source = "```\na <1>\n```\n<1> :foo[Z]{abbr=q}\n";
    let callouts = "carve.codeCallouts";
    assert!(
        standard(source, callouts)
            .contains("<li value=\"1\"><span class=\"ext-foo\" abbr=\"q\">Z</span></li>")
    );
    // A span reads the key `abbr` as an element, an extension as an attribute.
    let (html, _) = render(&json!(source), &[callouts], &[], &json!({}));
    assert!(
        html.contains("<span class=\"ext-foo\" ABBR=\"q\">Z</span>"),
        "{html}"
    );
}

/// carve#8632 (C2-X-055, C2-H-076).
#[test]
fn a_copied_term_or_description_keeps_its_attributes_and_leaves_its_id() {
    for (term, entry) in [
        (":foo[cat]{#c .k}", "<span class=\"ext-foo k\">cat</span>"),
        (
            ":foo[cat]{:fr}",
            "<span class=\"ext-foo\" lang=\"fr\">cat</span>",
        ),
        ("[cat]{#c}", "<span>cat</span>"),
    ] {
        let listed = standard(
            &format!("A :index[{term}].\n\n::: index\n:::\n"),
            "carve.index",
        );
        let item = format!("<li>{entry} <a href=\"#idx-cat-1\"");
        assert!(listed.contains(&item), "{listed}");
    }
    for (content, class) in [
        (":foo[abc]{#abc .c}", " class=\"ext-foo c\""),
        ("[abc]{#abc}", ""),
    ] {
        let source = format!(":cite[a; b]\n\n::: references\n:: a\n:: b\n: {content}\n:::\n");
        let html = standard(&source, "carve.cite");
        let first = format!("<li id=\"ref-a\"><span id=\"abc\"{class}>abc</span></li>");
        let second = format!("<li id=\"ref-b\"><span{class}>abc</span></li>");
        assert!(html.contains(&first) && html.contains(&second), "{html}");
    }
}

/// carve#8630 (C2-X-035).
#[test]
fn a_fallback_that_a_renderer_chooses_keeps_the_attributes_of_its_node() {
    let extensions = ["carve.wiki", "carve.cite", "carve.colorSwatch"];
    for (source, html) in [
        (":wiki[|x]{.k}", "<p><span class=\"k\">x</span></p>"),
        (":wiki[|x]{:fr}", "<p><span lang=\"fr\">x</span></p>"),
        (":wiki[|x]", "<p>x</p>"),
        (":cite[a]{.k}", "<p><span class=\"k\">a</span></p>"),
        (":cite[a]{:fr}", "<p><span lang=\"fr\">a</span></p>"),
        (
            ":cite[a]{locator=\"p. 4\"}",
            "<p><span locator=\"p. 4\">a</span></p>",
        ),
        (":cite[a]", "<p>a</p>"),
        (
            ":color[nope]{#i .k a=b}",
            "<p><span id=\"i\" class=\"k\" a=\"b\">nope</span></p>",
        ),
    ] {
        for mode in ["interactive", "static"] {
            let options = json!({"mode": mode});
            let result = render(&json!(source), &extensions, &extensions, &options);
            assert_eq!(result, (html.to_string(), json!([])), "{source}");
            assert_eq!(render(&json!(source), &extensions, &[], &options).0, html);
        }
    }
}

fn paragraph(text: &str) -> Value {
    json!({"type": "paragraph", "children": [{"type": "text", "value": text}]})
}

fn document(extension: &str, slots: &[&str], node: &Value) -> Value {
    json!({"type": "document", "astVersion": "3.0", "children": [node],
        "extensions": [{"name": extension, "version": "1", "required": false, "slots": slots}]})
}

#[test]
fn a_list_table_without_a_layout_writes_its_fallback_at_its_depth() {
    let table = |fields: Value| {
        let mut node = fields;
        node["type"] = json!("block_extension");
        node["name"] = json!("carve.listTable");
        node["version"] = json!("1");
        node["children"] = json!([]);
        node["slots"] = json!({"rows": [paragraph("r")]});
        node["fallback"] = json!([paragraph("a")]);
        node
    };
    let html = |node: &Value| {
        let name = "carve.listTable";
        let tree = document(name, &["rows"], node);
        render(&tree, &[name], &[name], &json!({})).0
    };
    assert_eq!(html(&table(json!({}))), "<p>a</p>");
    let node = table(json!({"attrs": {"classes": ["k"]}, "lang": "fr"}));
    assert_eq!(
        html(&node),
        "<div class=\"k\" lang=\"fr\">\n  <p>a</p>\n</div>"
    );
    let quote = json!({"type": "block_quote", "children": [node, paragraph("b")]});
    assert_eq!(
        html(&quote),
        "<blockquote>\n  <div class=\"k\" lang=\"fr\">\n    <p>a</p>\n  </div>\n  <p>b</p>\n</blockquote>"
    );
}

/// C2-H-009: a renderer that writes `lang` writes `dir` behind it.
#[test]
fn a_standard_renderer_writes_the_direction_of_its_node() {
    let inline = |name: &str, props: Value, slots: Value| {
        let mut node = json!({"type": "inline_extension", "name": name, "version": "1", "children": [], "props": props,
            "fallback": [{"type": "text", "value": "x"}], "lang": "fr", "dir": "rtl", "attrs": {"keyValues": [["dir", "ltr"]]}});
        if slots != json!({}) {
            node["slots"] = slots;
        }
        json!({"type": "paragraph", "children": [node]})
    };
    let details = json!({"type": "block_extension", "name": "carve.details", "version": "1", "children": [],
        "slots": {"body": [paragraph("a")]}, "fallback": [paragraph("a")], "lang": "fr", "dir": "rtl"});
    for (name, slots, node, tag) in [
        (
            "carve.colorSwatch",
            &["value"][..],
            inline(
                "carve.colorSwatch",
                json!({"value": "red"}),
                json!({"value": [{"type": "text", "value": "red"}]}),
            ),
            "<span class=\"swatch\"",
        ),
        (
            "carve.wiki",
            &[],
            inline("carve.wiki", json!({"target": "P"}), json!({})),
            "<a href=\"p\" class=\"wikilink\"",
        ),
        ("carve.details", &["title", "body"], details, "<details"),
    ] {
        let (html, _) = render(&document(name, slots, &node), &[name], &[name], &json!({}));
        assert!(html.contains(tag), "{html}");
        assert!(html.contains(" lang=\"fr\" dir=\"rtl\""), "{html}");
        assert!(!html.contains("ltr"), "{html}");
    }
}

/// C2-X-024: the node that a transform puts in place of another takes its language.
#[test]
fn a_replaced_node_keeps_its_language() {
    for (source, extension, tag) in [
        (
            "{:fr}\n::: toc\n:::\n\n= A\n",
            "carve.tocPlacement",
            "<nav class=\"toc\" lang=\"fr\"",
        ),
        (
            ":cite[a]{:fr}\n\n::: references\n:: a\n: A.\n:::\n",
            "carve.cite",
            "<span class=\"citation\" lang=\"fr\">",
        ),
        (
            "{:fr}\n```php\na <1>\n```\n",
            "carve.codeCallouts",
            "<pre lang=\"fr\">",
        ),
    ] {
        let html = standard(source, extension);
        assert!(html.contains(tag), "{html}");
    }
}
