//! An include in a slot of a standard extension renders its blocks in its place, and no level of a
//! chain takes a frame of the stack.

use carve::api::{IncludeAnswer, json};
use carve::include::{Cause, Includes, Request};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

/// The HTML of `source` with the included `files`.
fn render(extensions: &[&str], source: &str, files: HashMap<String, String>) -> String {
    render_as(extensions, false, source, files)
}

/// The roundtrip HTML of `source`, which includes the file `f` with `text`.
fn roundtrip(source: &str, text: &str) -> String {
    let files = [("f", text), ("empty", "")];
    let files = files.map(|(name, text)| (name.to_string(), text.to_string()));
    let extensions = ["carve.details", "carve.tabs", "carve.listTable"];
    render_as(&extensions, true, source, files.into())
}

fn render_as(
    extensions: &[&str],
    roundtrip: bool,
    source: &str,
    files: HashMap<String, String>,
) -> String {
    let resolver = move |request: &Request<'_>| {
        let text = files.get(request.path).ok_or(Cause::NotFound)?;
        Ok(IncludeAnswer::new(text.clone(), request.path.to_string()))
    };
    let mut extensions = extensions.to_vec();
    extensions.dedup();
    let renderers: HashMap<_, _> = extensions.iter().map(|name| (*name, "standard")).collect();
    let options = json!({"extensions": extensions, "renderers": renderers, "roundtrip": roundtrip});
    let request = json!({"call": "render", "source": source, "options": options}).to_string();
    let includes = Includes::new(Arc::new(resolver));
    let reply = json::call_with_includes(&request, includes);
    let reply: Value = serde_json::from_str(&reply).expect("reply");
    let html = reply.pointer("/ok/html").and_then(Value::as_str);
    html.unwrap_or_else(|| panic!("{reply}")).to_string()
}

/// A chain of `files` files, each with `blocks` nested blocks of `name` around the next file.
fn chain(extension: &str, name: &str, blocks: usize, files: usize) -> String {
    let text = |i: usize| {
        let inner = if i + 1 < files {
            format!("{{{{ {} }}}}", i + 1)
        } else {
            "end".to_string()
        };
        (0..blocks).fold(format!("{inner}\n"), |body, level| {
            let fence = ":".repeat(level + 3);
            format!("{fence} {name}\n{body}{fence}\n")
        })
    };
    let included = (1..files).map(|i| (i.to_string(), text(i))).collect();
    render(&[extension], &text(0), included)
}

const KINDS: [(&str, &str, &str); 3] = [
    ("carve.tocPlacement", "toc", "<nav"),
    ("carve.details", "details", "<details"),
    ("carve.spoilerBlock", "spoiler", "<details"),
];

#[test]
fn the_longest_chain_renders_on_a_small_stack() {
    // The frames of a debug build are several times as large.
    let stack = if cfg!(debug_assertions) {
        8 << 20
    } else {
        1 << 20
    };
    for (extension, name, tag) in KINDS {
        let run = move || chain(extension, name, 12, 17);
        let thread = std::thread::Builder::new().stack_size(stack).spawn(run);
        let html = thread.expect("a thread").join().expect("the render");
        assert_eq!(
            (html.matches(tag).count(), html.matches("end").count()),
            (12 * 17, 1),
            "{name}"
        );
    }
}

#[test]
fn an_include_in_a_slot_renders_its_blocks_in_its_place() {
    let cases = [
        (
            "carve.details",
            "::: details\nx\n\n{{ f }}\n\ny\n:::",
            "<details>\n  <summary>Details</summary>\n  <p>x</p>\n  <p>a</p>\n  <p>b</p>\n  <details>\n    <summary>Details</summary>\n\n  </details>\n  <p>y</p>\n</details>",
        ),
        (
            "carve.tabs",
            ":::: tabs\n::: tab \"T\"\n{{ f }}\n:::\n::::",
            "<div class=\"tabs\" role=\"group\" aria-label=\"Tabs\"><input type=\"radio\" name=\"tabs-1\" id=\"tabs-1-0\" checked><label for=\"tabs-1-0\">T</label><div class=\"tab-panel\" role=\"group\" aria-label=\"T\"><p>a</p>\n<p>b</p>\n<details>\n  <summary>Details</summary>\n\n</details></div></div>",
        ),
        (
            "carve.listTable",
            "::: list-table\n- - h\n  - {{ f }}\n:::",
            "<table>\n  <tbody>\n    <tr><td>h</td><td><p>a</p>\n<p>b</p>\n<details>\n  <summary>Details</summary>\n\n</details></td></tr>\n  </tbody>\n</table>",
        ),
        (
            "carve.listTable",
            "::: list-table\n- - h\n  - {{ one }}\n:::",
            "<table>\n  <tbody>\n    <tr><td>h</td><td><p>one</p></td></tr>\n  </tbody>\n</table>",
        ),
    ];
    for (extension, source, expected) in cases {
        let files = [
            ("f", "a\n\nb\n\n::: details\n{{ empty }}\n:::"),
            ("empty", ""),
            ("one", "one"),
        ];
        let files = files.map(|(name, text)| (name.to_string(), text.to_string()));
        let html = render(&[extension, "carve.details"], source, files.into());
        assert_eq!(html, expected, "{source}");
    }
}

#[test]
fn a_duplicate_id_in_a_slot_names_its_first_node() {
    // C2-N-075, C2-H-024: the included text reads as it would in the place of the directive.
    let figure = "{#f}\n![a](a.png)\n^ Figure #: A\n\nSee </#f>.";
    for (extension, open, close) in [
        ("carve.details", "::: details\n", "\n:::"),
        ("carve.spoilerBlock", "::: spoiler\n", "\n:::"),
        ("carve.tabs", ":::: tabs\n::: tab \"T\"\n", "\n:::\n::::"),
    ] {
        let source = |body: &str| format!("{figure}\n\n{open}{body}{close}");
        let files = HashMap::from([("f".to_string(), figure.to_string())]);
        let included = render(&[extension], &source("{{ f }}"), files);
        let written = render(&[extension], &source(figure), HashMap::new());
        assert_eq!(included, written, "{extension}");
        let links = included.matches("<a href=\"#f\">Figure 1</a>").count();
        assert_eq!(links, 2, "{extension}: {included}");
    }
}

#[test]
fn a_definition_of_an_included_file_in_a_slot_gets_no_document_template() {
    // C2-N-079, with and without an include below that flattens the list again.
    for (file, text) in [
        (
            "ABC\n\n*[ABC]: A\n\n{{ empty }}",
            "<p><abbr title=\"A\">ABC</abbr></p>",
        ),
        ("ABC\n\n*[ABC]: A", "<p><abbr title=\"A\">ABC</abbr></p>"),
    ] {
        for (open, close) in [
            ("::: details\n", "\n:::"),
            (":::: tabs\n::: tab \"T\"\n", "\n:::\n::::"),
            ("::: list-table\n- - h\n  - ", "\n:::"),
        ] {
            let html = roundtrip(&format!("{open}{{{{ f }}}}{close}"), file);
            assert!(html.contains(text), "{html}");
            assert!(!html.contains("<template"), "{html}");
        }
    }
}

#[test]
fn a_snippet_definition_of_an_included_file_in_a_slot_keeps_its_scope() {
    let html = roundtrip("::: details\n{{ f }}\n:::", "{$s}: S\n\n{{ empty }}");
    let template =
        "<template data-carve-snippets data-carve-snippet-scope=\"include\">{$s}: S</template>";
    assert!(html.contains(template), "{html}");
}

#[test]
fn a_run_of_abbreviations_in_a_slot_goes_on_behind_an_empty_include() {
    // Only a tree holds a definition in a slot: in a source it is text there.
    let definition = |key: &str| json!({"type": "abbreviation_def", "namespace": "abbr", "key": key, "expansion": "x"});
    let include = |children: Value| json!({"type": "include", "path": "e", "file": "e", "children": children});
    let empty = include(json!([]));
    let one = ["*[A]: x\n\n*[B]: x"].as_slice();
    // C2-N-079: a definition of an included file gets no template, and ends the run.
    let two = ["*[A]: x", "*[B]: x"].as_slice();
    for (between, templates) in [
        (vec![empty.clone()], one),
        (vec![empty.clone(), empty.clone()], one),
        (vec![include(json!([empty]))], one),
        (vec![include(json!([definition("Z")]))], two),
    ] {
        let mut body = vec![definition("A")];
        body.extend(between.iter().cloned());
        body.push(definition("B"));
        let details = json!({
            "type": "block_extension", "name": "carve.details", "version": "1", "children": [],
            "slots": {"title": [], "body": body}, "fallback": between,
        });
        let tree = json!({
            "type": "document", "astVersion": "3.0", "srcByteLength": 0, "children": [details],
            "stages": ["includeExpansion", "referenceResolution", "tableAlignment"],
            "extensions": [{"name": "carve.details", "version": "1", "required": false, "slots": ["title", "body"]}],
        });
        let options = json!({"extensions": ["carve.details"], "renderers": {"carve.details": "standard"}, "roundtrip": true});
        let reply =
            json::call(&json!({"call": "render", "tree": tree, "options": options}).to_string());
        let reply: Value = serde_json::from_str(&reply).expect("reply");
        let html = reply.pointer("/ok/html").and_then(Value::as_str);
        let html = html.unwrap_or_else(|| panic!("{reply}"));
        let found: Vec<_> = html
            .split("<template data-carve-abbreviations>")
            .skip(1)
            .filter_map(|rest| rest.split("</template>").next())
            .collect();
        assert_eq!(found, templates, "{html}");
    }
}

#[test]
fn a_heading_reference_of_an_included_file_in_a_slot_reads_the_heading() {
    // C2-N-075: as the same text does in the place of the directive.
    let source = |body: &str| format!("{{#deep}}\n= Target\n\n::: details\n{body}\n:::");
    let reference = "See </#deep>.";
    let files = HashMap::from([("f".to_string(), reference.to_string())]);
    let included = render(&["carve.details"], &source("{{ f }}"), files);
    let written = render(&["carve.details"], &source(reference), HashMap::new());
    assert_eq!(included, written);
    let link = r##"See <a href="#deep">Target</a>."##;
    assert!(included.contains(link), "{included}");
}

#[test]
fn a_snippet_of_an_included_file_in_a_slot_resolves_in_its_file() {
    // C2-N-092: the copy reads the definitions of its own file, as without the extension around it.
    let cases = [
        (
            "ABC",
            "*[ABC]: inside",
            r#"<abbr title="inside">ABC</abbr>"#,
        ),
        ("[g][r]", "[r]: /in", r#"<a href="/in">g</a>"#),
        ("![g][r]", "[r]: /in", r#"<img src="/in" alt="g">"#),
        ("n[^r]", "[^r]: inside", r#"role="doc-noteref""#),
    ];
    let around = [
        ("carve.details", "::: details\n", "\n:::"),
        ("carve.spoilerBlock", "::: spoiler\n", "\n:::"),
        ("carve.tabs", ":::: tabs\n::: tab \"T\"\n", "\n:::\n::::"),
        ("carve.listTable", "::: list-table\n- - h\n  - ", "\n:::"),
    ];
    for (value, definition, expected) in cases {
        let text = format!("Use {{{{ $s }}}}.\n\n{{$s}}: {value}\n\n{definition}");
        for (extension, open, close) in around {
            let source = format!("{open}{{{{ f }}}}{close}\n\n[r]: /out");
            let files = HashMap::from([("f".to_string(), text.clone())]);
            let html = render(&[extension], &source, files);
            assert!(html.contains(expected), "{extension} {value}: {html}");
        }
    }
}
