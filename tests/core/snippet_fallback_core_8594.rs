//! carve#8594, #6199, #6200, #6203: an extension in a snippet copy, in the slot and in the
//! fallback of the node around it, and the content of a renderer in link text.
use carve::api::json::call;
use serde_json::{Value, json};

const GLOSSARY: &str = "\n\n::: glossary\n:: API\n: An.\n:::\n";
const TERM: &[&str] = &["carve.glossary", "carve.term"];
const INDEX: &[&str] = &["carve.index", "carve.indexTerm"];

fn ok(name: &str, source: &str, extensions: &[&str]) -> Value {
    let renderers: serde_json::Map<String, Value> = extensions
        .iter()
        .filter(|name| **name != "carve.tab") // written by the renderer of `carve.tabs`
        .map(|name| ((*name).to_string(), json!("standard")))
        .collect();
    let options = json!({"extensions": extensions, "renderers": renderers});
    let request = json!({"call": name, "source": source, "options": options});
    let answer: Value = serde_json::from_str(&call(&request.to_string())).unwrap();
    assert!(answer.get("ok").is_some(), "{source}: {answer}");
    answer["ok"].clone()
}

/// The HTML of `source`, which may report nothing.
fn html(source: &str, extensions: &[&str]) -> String {
    let result = ok("renderWithDiagnostics", source, extensions);
    assert_eq!(result["diagnostics"], json!([]), "{source}");
    result["html"].as_str().unwrap().to_string()
}

/// The extension nodes that stand in the fallback of another.
fn in_fallbacks(node: &Value, inside: bool) -> usize {
    match node {
        Value::Array(items) => items.iter().map(|n| in_fallbacks(n, inside)).sum(),
        Value::Object(map) => {
            let ty = map.get("type").and_then(Value::as_str).unwrap_or("");
            let extension = matches!(ty, "inline_extension" | "block_extension");
            let below = |(key, child): (&String, &Value)| {
                in_fallbacks(child, inside || (extension && key == "fallback"))
            };
            usize::from(inside && extension) + map.iter().map(below).sum::<usize>()
        }
        _ => 0,
    }
}

#[test]
fn the_fallback_of_a_view_holds_the_core_form_and_the_slot_the_extension() {
    let view = ok(
        "renderView",
        "{$s}: a :term[*b*]{#i .k n=v :de}\n\n:term[{{ $s }}]\n",
        TERM,
    );
    assert_eq!(in_fallbacks(&view, false), 0, "{view}");
    let node = view.pointer("/tree/children/1/children/0").unwrap();
    assert_eq!(node["slots"]["text"][1]["name"], "carve.term");
    let span = &node["fallback"][1];
    assert_eq!(span["type"], "span");
    assert_eq!(
        span["attrs"],
        json!({"classes": ["ext-term", "k"], "keyValues": [["n", "v"]]})
    );
    assert_eq!(span["lang"], "de");
    assert_eq!(span["children"][0]["type"], "strong");
    assert_eq!(span["origin"]["name"], "s");
}

#[test]
fn a_copy_in_a_claimed_fence_caption_reads_as_the_text_written_there() {
    let extensions = [TERM, &["carve.fencedRender.mermaid"]].concat();
    let fence = "```mermaid\ngraph\n```\n^ Cap ";
    for inline in [
        ":term[API]",
        ":term[API]{.k}",
        ":term[API]{:de}",
        ":b[API]",
        "*:term[:b[API]]*",
    ] {
        assert_eq!(
            html(
                &format!("{{$s}}: {inline}\n\n{fence}{{{{ $s }}}}\n"),
                &extensions
            ),
            html(&format!("{fence}{inline}\n"), &extensions),
            "{inline}"
        );
    }
}

#[test]
fn no_host_keeps_an_extension_in_a_fallback() {
    let extensions = [TERM, INDEX, &["carve.tabs", "carve.tab", "carve.details"]].concat();
    let hosts = [
        "See :term[{{ $s }}].",
        "> - :b[:term[x {{ $s }}]]",
        ":::: tabs\n::: tab \"A {{ $s }}\"\n:term[{{ $s }}]\n:::\n::::",
        "::: details \"T {{ $s }}\"\n{{ $s }}\n:::",
    ];
    let snippets = [
        ":term[API]",
        ":b[:term[API]]",
        ":index[API]",
        "^[:term[API]]",
        "{{ $t }}",
        ":term[{{ $t }}]",
    ];
    for host in hosts {
        for snippet in snippets {
            let source =
                format!("{{.d}}\n{{$s}}: {snippet}\n{{$t}}: *:term[API]*\n\n{host}{GLOSSARY}");
            assert_eq!(
                in_fallbacks(&ok("renderView", &source, &extensions), false),
                0,
                "{source}"
            );
            html(&source, &extensions);
        }
    }
}

#[test]
fn a_use_only_in_a_slot_is_expanded() {
    assert_eq!(
        html("{$s}: :b[API]\n\nSee :index[{{ $s }}].\n", INDEX),
        "<p>See <span id=\"idx-api-1\" class=\"index-term\"></span>.</p>"
    );
}

#[test]
fn slots_and_fields_are_numbered_in_declared_order() {
    let tabs = [INDEX, &["carve.tabs", "carve.tab"]].concat();
    let out = html(
        ":::: tabs\n::: tab \"C *:index[API]*\"\n:index[API]\n:::\n::::\n",
        &tabs,
    );
    assert!(
        out.contains(
            "C <strong><span id=\"idx-api-1\" class=\"index-term\"></span></strong></label>"
        ),
        "{out}"
    );
    assert!(
        out.contains("<p><span id=\"idx-api-2\" class=\"index-term\"></span></p>"),
        "{out}"
    );
    let quote = html("> :index[API]\n^ By :index[API]\n", INDEX);
    assert!(quote.find("idx-api-1") < quote.find("idx-api-2"), "{quote}");
}

#[test]
fn a_link_in_a_renderer_slot_opens_no_anchor_in_link_text() {
    for (source, expected) in [
        (
            "See [:term[[x](/u)]](/v).",
            "<p>See <a href=\"/v\"><span class=\"term\">x</span></a>.</p>",
        ),
        (
            "[:term[:term[<https://a.b>]]](/v)",
            "<p><a href=\"/v\"><span class=\"term\"><span class=\"term\">https://a.b</span></span></a></p>",
        ),
        (
            ":term[[x](/u)] [y](/v)",
            "<p><span class=\"term\"><a href=\"/u\">x</a></span> <a href=\"/v\">y</a></p>",
        ),
    ] {
        assert_eq!(html(source, &["carve.term"]), expected);
    }
}

#[test]
fn a_note_in_a_renderer_slot_stands_behind_the_link() {
    let out = html(
        "[:term[a[^n]] b[^m]](/v)\n\n[^n]: N\n\n[^m]: M\n",
        &["carve.term"],
    );
    let line = out.lines().next().unwrap();
    assert!(
        line.starts_with("<p><a href=\"/v\"><span class=\"term\">a</span> b</a><a id="),
        "{out}"
    );
    let marks = |n| line.find(&format!("<sup>{n}</sup>")).unwrap();
    assert!(marks(1) < marks(2), "{out}");
    assert_eq!(out.matches("doc-endnotes").count(), 1, "{out}");
}
