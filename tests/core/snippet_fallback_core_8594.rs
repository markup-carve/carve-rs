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

/// The diagnostics of a supplied tree that holds `nodes`, as code and path.
fn findings(nodes: &Value) -> Vec<(String, String)> {
    let declared = |name, slots: &[&str]| json!({"name": name, "version": "1", "required": false, "slots": slots});
    let tree = json!({
        "type": "document", "astVersion": "3.0", "children": nodes,
        "stages": ["referenceResolution", "tableAlignment"],
        "extensions": [declared("carve.term", &["text"]), declared("ex.test", &[])],
    });
    let options = json!({"extensions": ["carve.term"], "renderers": {"carve.term": "standard"}});
    let request = json!({"call": "renderWithDiagnostics", "tree": tree, "options": options});
    let answer: Value = serde_json::from_str(&call(&request.to_string())).unwrap();
    let found = answer["ok"]["diagnostics"].as_array().expect("a render");
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    found
        .iter()
        .map(|d| (text(&d["code"]), text(&d["path"])))
        .collect()
}

fn extension(name: &str, fields: &Value) -> Value {
    let mut node = json!({"type": "inline_extension", "name": name, "children": []});
    if name.contains('.') {
        node["version"] = json!("1");
    }
    for (key, value) in fields.as_object().unwrap() {
        node[key] = value.clone();
    }
    node
}

#[test]
fn a_finding_in_a_core_copy_names_the_authored_node() {
    let text = json!({"type": "text", "value": "a"});
    let link = json!({"type": "link", "href": "javascript:x", "children": [text]});
    let bare = extension("ex.test", &json!({"fallback": [text, link]}));
    let classes = json!({"fallback": [link], "attrs": {"classes": ["k"]}});
    for (definition, paths) in [
        (json!([text, bare, link]), vec!["1/fallback/1", "2"]),
        (
            json!([extension("ex.test", &classes)]),
            vec!["0/fallback/0"],
        ),
        (
            json!([extension("foo", &json!({"children": [bare]}))]),
            vec!["0/children/0/fallback/1"],
        ),
        (
            json!([{"type": "strong", "children": [bare, link]}]),
            vec!["0/children/0/fallback/1", "0/children/1"],
        ),
    ] {
        let snippet = json!({"type": "snippet_use", "mode": "inline", "name": "s"});
        let nodes = json!([
            {"type": "snippet_definition", "name": "s", "children": definition},
            {"type": "paragraph", "children": [extension("ex.test", &json!({"fallback": [snippet]}))]},
        ]);
        let denied = findings(&nodes)
            .into_iter()
            .filter(|(code, _)| code == "destination-denied");
        let expected: Vec<_> = paths
            .iter()
            .map(|p| format!("/children/0/children/{p}/href"))
            .collect();
        assert_eq!(
            denied.map(|(_, path)| path).collect::<Vec<_>>(),
            expected,
            "{definition}"
        );
    }
}

#[test]
fn an_unresolved_use_in_a_slot_has_a_path() {
    let snippet = json!({"type": "snippet_use", "mode": "inline", "name": "none"});
    let term = extension(
        "carve.term",
        &json!({"slots": {"text": [snippet]}, "fallback": []}),
    );
    let found = findings(&json!([{"type": "paragraph", "children": [term]}]));
    let path = "/children/0/children/0/slots/text/0";
    assert_eq!(
        found,
        [("snippet-unresolved".to_string(), path.to_string())]
    );
}

#[test]
fn a_note_of_a_copied_extension_names_its_use_behind_the_link() {
    let source = "{$s}: :term[a[^n]]\n\n[{{ $s }}](/v)\n\n[^n]: Body\n";
    let options = json!({"extensions": ["carve.term"], "renderers": {"carve.term": "standard"}, "roundtrip": true});
    let request = json!({"call": "render", "source": source, "options": options});
    let answer: Value = serde_json::from_str(&call(&request.to_string())).unwrap();
    let out = answer["ok"]["html"].as_str().expect("a render");
    assert!(out.contains("</a><a id=\"fnref1\""), "{out}");
    assert!(
        out.contains("data-carve-snippet-mark=\"1\"><sup>1</sup>"),
        "{out}"
    );
    let request = json!({"call": "importDocument", "from": "html", "source": out});
    let answer: Value = serde_json::from_str(&call(&request.to_string())).unwrap();
    let source = answer["ok"].to_string();
    assert!(source.contains("[{{ $s }}](/v)\\n"), "{source}");
}

/// carve#8661 (ruled A, C2-N-091): a copied index entry in the caption of a
/// claimed code block reads as the text written there.
#[test]
fn a_copied_index_entry_in_a_claimed_caption_reads_as_written() {
    let fences = [INDEX, &["carve.fencedRender.mermaid"]].concat();
    let source = "{$s}: :index[a]\n\n```mermaid\ngraph\n```\n^ Cap {{ $s }} z\n\n```mermaid\ngraph\n```\n^ Cap :index[a] z\n";
    let out = html(source, &fences);
    assert_eq!(
        out.matches("<figcaption>Cap <span class=\"ext-index\">a</span> z</figcaption>")
            .count(),
        2,
        "{out}"
    );
    let marked = html(
        "{$s}: x :index[*a*]{.k} y\n\n```mermaid\ngraph\n```\n^ Cap {{ $s }}\n",
        &fences,
    );
    assert!(
        marked.contains(
            "<figcaption>Cap x <span class=\"ext-index k\"><strong>a</strong></span> y</figcaption>"
        ),
        "{marked}"
    );
}

/// carve#8682 point 4: a wiki link and a citation keep their text in the source record only.
#[test]
fn a_copied_wiki_link_in_a_claimed_caption_reads_as_written() {
    let extensions = [
        INDEX,
        &["carve.fencedRender.mermaid", "carve.wiki", "carve.cite"],
    ]
    .concat();
    let fence = "```mermaid\ngraph\n```\n^ Cap ";
    let defs = "\n\n[k]: /k\n\n[^z]: Note\n\n*[HTML]: Hyper\n";
    let wiki = html(
        &format!("{{$s}}: :index[:wiki[P|*T*]]\n\n{fence}{{{{ $s }}}} z\n"),
        &extensions,
    );
    assert!(
        wiki.contains("<figcaption>Cap <span class=\"ext-index\"><span class=\"ext-wiki\">P|<strong>T</strong></span></span> z</figcaption>"),
        "{wiki}"
    );
    for inline in [
        ":wiki[P|*T*]{.k :fr}",
        ":wiki[a\\|b]",
        ":wiki[[k][k]|a[^z]]",
        ":wiki[HTML|:wiki[Q|R]]",
        ":cite[*a* p. 3]",
        ":index[*:wiki[|x]* :foo[:wiki[P|T]]]",
    ] {
        assert_eq!(
            html(
                &format!("{{$s}}: {inline}\n\n{fence}{{{{ $s }}}} z{defs}"),
                &extensions
            ),
            html(&format!("{fence}{inline} z{defs}"), &extensions),
            "{inline}"
        );
    }
}

#[test]
fn a_loss_in_a_copied_wiki_text_names_the_wiki_link() {
    let source = "{$s}: a *:wiki[[x](javascript:a)|y]*\n\n```mermaid\ngraph\n```\n^ {{ $s }}\n";
    let result = ok(
        "renderWithDiagnostics",
        source,
        &["carve.fencedRender.mermaid", "carve.wiki"],
    );
    let paths: Vec<_> = result["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["path"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(paths, ["/children/0/children/1/children/0/href"]);
}

/// The text read from a source record has no place in the document.
#[test]
fn an_unknown_use_in_a_copied_wiki_text_has_no_range_of_its_own() {
    let source = "intro\n\n{$s}: :wiki[P|{{ $unknown }}]\n\n```mermaid\ngraph\n```\n^ {{ $s }}\n";
    let result = ok(
        "renderWithDiagnostics",
        source,
        &["carve.fencedRender.mermaid", "carve.wiki"],
    );
    let found = result["diagnostics"].as_array().unwrap();
    let authored = source.find("{{ $unknown").unwrap();
    for entry in found {
        let start = entry.pointer("/range/startOffset").and_then(Value::as_u64);
        assert!(start.is_none_or(|at| at >= authored as u64), "{entry}");
    }
}

/// The captions of `files["doc.crv"]`, whose includes read the other files.
fn captions_with_files(files: &[(&'static str, String)]) -> Vec<String> {
    use carve::include::{Cause, Includes, Request};
    let texts: std::collections::HashMap<_, _> = files.iter().cloned().collect();
    let doc = texts["doc.crv"].clone();
    let resolver = std::sync::Arc::new(move |request: &Request<'_>| {
        let text = texts.get(request.path).ok_or(Cause::NotFound)?;
        Ok(carve::api::IncludeAnswer::new(
            text.clone().into_bytes(),
            request.path.to_string(),
        ))
    });
    let options = json!({
        "extensions": ["carve.wiki", "carve.fencedRender.mermaid"],
        "renderers": {"carve.wiki": "standard", "carve.fencedRender.mermaid": "standard"},
    });
    let request = json!({"call": "render", "source": doc, "options": options}).to_string();
    let answer = carve::api::json::call_with_includes(&request, Includes::new(resolver));
    let answer: Value = serde_json::from_str(&answer).unwrap();
    let html = answer["ok"]["html"].as_str().expect("a render");
    html.split("<figcaption>")
        .skip(1)
        .filter_map(|part| part.split("</figcaption>").next())
        .map(str::to_string)
        .collect()
}

/// carve-rs#6255: C2-N-092 reads a copy in the file of its definition, then outward.
#[test]
fn a_copied_wiki_text_reads_the_definitions_of_the_file_of_its_snippet() {
    const FENCE: &str = "```mermaid\ngraph\n```\n^ ";
    const DEFS: &str = "*[HTML]: Other\n\n[k]: /other\n";
    for text in ["P|HTML", "P|[k]", "[k][]|HTML", "P|*HTML [x][k]*"] {
        let wiki = format!(":wiki[{text}]");
        let snippet = format!("{{$s}}: {wiki}\n\n");
        let used = format!("{FENCE}{{{{ $s }}}}\n\n");
        let direct = format!("{FENCE}{wiki}\n\n");
        let own = "*[HTML]: Own\n\n[k]: /own\n\n";
        let cases: &[&[(&'static str, String)]] = &[
            // An unrelated include, before and after the use, and in a container.
            &[
                (
                    "doc.crv",
                    format!("{snippet}{{{{ b.crv }}}}\n\n{used}{direct}"),
                ),
                ("b.crv", DEFS.into()),
            ],
            &[
                (
                    "doc.crv",
                    format!("{snippet}{used}{direct}> {{{{ b.crv }}}}\n"),
                ),
                ("b.crv", DEFS.into()),
            ],
            // The document's own definition wins over the include's, in either order.
            &[
                (
                    "doc.crv",
                    format!("{{{{ b.crv }}}}\n\n{snippet}{used}{direct}{own}"),
                ),
                ("b.crv", DEFS.into()),
            ],
            // The snippet stands in an include beside another one.
            &[
                (
                    "doc.crv",
                    format!("{{{{ b.crv }}}}\n\n{{{{ a.crv }}}}\n\n{used}"),
                ),
                ("a.crv", format!("{snippet}{direct}")),
                ("b.crv", DEFS.into()),
            ],
            // Its own file defines the names, and the document defines them too.
            &[
                ("doc.crv", format!("{used}{{{{ a.crv }}}}\n\n{DEFS}")),
                ("a.crv", format!("{snippet}{direct}{own}")),
            ],
            // Only a file around it defines them.
            &[
                ("doc.crv", format!("{used}{{{{ a.crv }}}}\n\n{own}")),
                ("a.crv", "{{ c.crv }}\n\n{{ b.crv }}\n".into()),
                ("b.crv", DEFS.into()),
                ("c.crv", format!("{snippet}{direct}")),
            ],
            // A file it includes never reaches outward.
            &[
                ("doc.crv", format!("{used}{{{{ a.crv }}}}\n")),
                ("a.crv", format!("{snippet}{direct}{{{{ b.crv }}}}\n")),
                ("b.crv", DEFS.into()),
            ],
        ];
        for files in cases {
            let found = captions_with_files(files);
            assert_eq!(found.len(), 2, "{files:?}: {found:?}");
            assert_eq!(found[0], found[1], "{files:?}");
        }
    }
}

#[test]
fn an_unrelated_include_leaves_a_copied_wiki_text_as_written() {
    let fence = "```mermaid\ngraph\n```\n^ Cap ";
    let found = captions_with_files(&[
        (
            "doc.crv",
            format!(
                "{{$s}}: :wiki[P|HTML]\n\n{{{{ b.crv }}}}\n\n{fence}{{{{ $s }}}}\n\n{fence}:wiki[P|HTML]\n"
            ),
        ),
        ("b.crv", "*[HTML]: Other\n".into()),
    ]);
    assert_eq!(found, ["Cap <span class=\"ext-wiki\">P|HTML</span>"; 2]);
}

/// Each file keeps its own scope when the uses of its snippets alternate with another file's.
#[test]
fn copied_wiki_texts_of_two_includes_keep_their_scopes_in_any_order() {
    let file = |name: &str| {
        format!(
            "{{${name}}}: :wiki[P|HTML]\n\n{{${name}2}}: :wiki[Q|[k] CSS]\n\n*[HTML]: {name}\n\n[k]: /{name}\n"
        )
    };
    let uses: String = ["a", "b", "a2", "b2"]
        .iter()
        .map(|name| format!("```mermaid\ngraph\n```\n^ {{{{ ${name} }}}}\n\n"))
        .collect();
    let found = captions_with_files(&[
        (
            "doc.crv",
            format!("{uses}{{{{ a.crv }}}}\n\n{{{{ b.crv }}}}\n\n*[CSS]: Root\n"),
        ),
        ("a.crv", file("a")),
        ("b.crv", file("b")),
    ]);
    let html =
        |name| format!("<span class=\"ext-wiki\">P|<abbr title=\"{name}\">HTML</abbr></span>");
    let link = |name| {
        format!(
            "<span class=\"ext-wiki\">Q|<a href=\"/{name}\">k</a> <abbr title=\"Root\">CSS</abbr></span>"
        )
    };
    assert_eq!(found, [html("a"), html("b"), link("a"), link("b")]);
}
