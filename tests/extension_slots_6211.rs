//! The core writes the slots of a standard extension where they stand in the tree: no level
//! copies its body, and a slot keeps its snippet carriers and the paths of its findings.
//! A program of its own: it counts allocations with a global allocator.
use serde_json::{Value, json};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counting;

thread_local! {
    static BYTES: Cell<usize> = const { Cell::new(0) };
}

// SAFETY: every call goes to the system allocator unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = BYTES.try_with(|b| b.set(b.get() + layout.size()));
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn call(request: &Value) -> Value {
    let reply = carve::api::json::call(&request.to_string());
    let reply: Value = serde_json::from_str(&reply).expect("reply");
    reply.get("ok").unwrap_or_else(|| panic!("{reply}")).clone()
}

fn bytes(request: &Value) -> usize {
    let request = request.to_string();
    let before = BYTES.get();
    let reply = carve::api::json::call(&request);
    assert!(reply.starts_with("{\"ok\""));
    BYTES.get() - before
}

/// Render options with the standard renderers of `extensions`.
fn options(extensions: &[&str], roundtrip: bool) -> Value {
    let renderers: serde_json::Map<_, _> = extensions
        .iter()
        .map(|name| ((*name).to_string(), json!("standard")))
        .collect();
    json!({"extensions": extensions, "renderers": renderers, "roundtrip": roundtrip})
}

/// Puts one more level around a body; the index is the depth below it.
type Level = fn(&str, usize) -> String;

/// What a render of `depth` levels allocates.
fn render_bytes(depth: usize, extension: &str, level: Level) -> usize {
    let source = (0..depth).fold("x\n".to_string(), |body, i| level(&body, i));
    let options = options(&[extension], false);
    bytes(&json!({"call": "render", "source": source, "options": options}))
}

#[test]
fn a_nest_allocates_in_proportion_to_its_tree() {
    let details = |body: &str, i: usize| {
        let fence = ":".repeat(i + 3);
        format!("{fence} details \"t\"\n{body}{fence}\n\npara\n")
    };
    let tabs = |body: &str, i: usize| {
        let (tab, group) = (":".repeat(2 * i + 3), ":".repeat(2 * i + 4));
        format!("{group} tabs\n{tab} tab \"t\"\n{body}{tab}\n{group}\n")
    };
    let nests: [(&str, Level); 2] = [("carve.details", details), ("carve.tabs", tabs)];
    for (extension, level) in nests {
        let (small, large) = (
            render_bytes(20, extension, level),
            render_bytes(40, extension, level),
        );
        assert!(2 * large < 9 * small, "{extension}: {small} to {large}");
    }
}

#[test]
fn a_snippet_use_in_a_claimed_slot_keeps_its_carrier() {
    let all = [
        "carve.term",
        "carve.details",
        "carve.toc",
        "carve.tocPlacement",
        "carve.headingNumbers",
    ];
    for (extensions, source, expected) in [
        (
            &all[..1],
            "See :term[{{ $s }}].",
            "<p>See <span class=\"term\"><span data-carve-snippet=\"1:inline:$s\">API</span></span>.</p>",
        ),
        // A document transform rebuilds the tree before the slots are written.
        (
            &all[..],
            "See :term[{{ $s }}].",
            "<p>See <span class=\"term\"><span data-carve-snippet=\"1:inline:$s\">API</span></span>.</p>",
        ),
        (
            &all[..],
            ":::: details \"{{ $s }}\"\npre {{ $s }}\n::::",
            "<details>\n  <summary><span data-carve-snippet=\"1:inline:$s\">API</span></summary>\n  \
             <p>pre <span data-carve-snippet=\"2:inline:$s\">API</span></p>\n</details>",
        ),
        // The placement moves the body out of the block and keeps the title.
        (
            &all[..],
            ":::: toc \"{{ $s }}\"\npre {{ $s }}\n::::\n\n= h",
            "<p>pre <span data-carve-snippet=\"1:inline:$s\">API</span></p>",
        ),
    ] {
        let html = call(
            &json!({"call": "render", "source": format!("{{$s}}: API\n\n{source}"),
            "options": options(extensions, true)}),
        );
        let html = html["html"].as_str().expect("HTML");
        assert!(html.contains("<template data-carve-snippets>{$s}: API</template>"));
        assert!(html.contains(expected), "{source}: {html}");
        assert_eq!(
            html.matches("data-carve-snippet=").count(),
            source.matches("$s").count(),
            "{html}"
        );
    }
}

/// A paragraph with one `carve.term` whose named slot holds `nodes`.
fn term(nodes: &Value) -> Value {
    json!({"type": "paragraph", "children": [{
        "type": "inline_extension", "name": "carve.term", "version": "1", "children": [],
        "slots": {"text": nodes}, "fallback": [{"type": "text", "value": "z"}],
    }]})
}

fn rendered(children: &Value) -> Value {
    let declared = |name: &str, slots: &Value| json!({"name": name, "version": "1", "required": false, "slots": slots});
    let tree = json!({"type": "document", "astVersion": "3.0", "children": children,
        "extensions": [declared("carve.term", &json!(["text"])), declared("ex.test", &json!([]))]});
    call(
        &json!({"call": "renderWithDiagnostics", "tree": tree, "options": options(&["carve.term"], false)}),
    )
}

#[test]
fn a_finding_on_a_snippet_copy_in_a_named_slot_names_the_definition() {
    let link = json!({"type": "link", "href": "javascript:a",
        "children": [{"type": "text", "value": "l"}]});
    let report = rendered(&json!([
        {"type": "paragraph", "children": [{"type": "text", "value": "q"}]},
        {"type": "snippet_definition", "name": "s", "children": [{"type": "inline_extension",
            "name": "ex.test", "version": "1", "children": [], "fallback": [link]}]},
        term(&json!([{"type": "text", "value": "a "},
            {"type": "snippet_use", "name": "s", "mode": "inline"}])),
    ]));
    let paths: Vec<_> = report["diagnostics"]
        .as_array()
        .expect("diagnostics")
        .iter()
        .map(|d| (d["code"].as_str(), d["path"].as_str()))
        .collect();
    assert_eq!(
        paths,
        [
            (
                Some("extension-fallback-rendered"),
                Some("/children/1/children/0")
            ),
            (
                Some("destination-denied"),
                Some("/children/1/children/0/fallback/0/href")
            ),
        ]
    );
}

#[test]
fn the_long_description_of_an_image_in_a_slot_follows_the_paragraph() {
    let report = rendered(&json!([term(&json!([
        {"type": "text", "value": "p"},
        {"type": "image", "src": "x", "alt": "h", "longDescription": [
            {"type": "paragraph", "children": [{"type": "text", "value": "description"}]}]},
    ]))]));
    assert_eq!(
        report["html"],
        "<p><span class=\"term\">p<img src=\"x\" alt=\"h\"></span></p>\n<p>description</p>"
    );
}

#[test]
fn a_heading_keeps_its_carrier_and_its_copy_in_a_table_of_contents_has_none() {
    for (extensions, renderers) in [
        (&["carve.toc"][..], false),
        (&["carve.toc", "carve.headingNumbers"][..], true),
    ] {
        let mut options = options(extensions, true);
        if !renderers {
            options["renderers"] = json!({});
        }
        let reply = call(
            &json!({"call": "render", "source": "{$s}: API\n\n= H {{ $s }}", "options": options}),
        );
        let html = reply["html"].as_str().expect("HTML");
        let carrier = "H <span data-carve-snippet=\"1:inline:$s\">API</span></h1>";
        assert!(html.contains(carrier), "{html}");
        assert_eq!(html.matches("data-carve-snippet=").count(), 1, "{html}");
    }
}

#[test]
fn an_expanded_include_in_a_slot_renders_its_content() {
    let include = json!({"type": "include", "path": "part.crv", "file": "part.crv", "children": [
        {"type": "paragraph", "children": [{"type": "text", "value": "inside"}]}]});
    let block = |name: &str, slots: Value| {
        json!({"type": "block_extension", "name": name, "version": "1",
            "children": [], "fallback": [], "slots": slots})
    };
    let title = json!([{"type": "text", "value": "t"}]);
    let tab = block(
        "carve.tab",
        json!({"title": title.clone(), "body": [include.clone()]}),
    );
    for (name, extension) in [
        (
            "carve.details",
            block("carve.details", json!({"title": title, "body": [include]})),
        ),
        ("carve.tabs", block("carve.tabs", json!({"tabs": [tab]}))),
    ] {
        let declared = |name: &str, slots: Value| json!({"name": name, "version": "1", "required": false, "slots": slots});
        let tree = json!({"type": "document", "astVersion": "3.0", "children": [extension],
            "extensions": [declared("carve.details", json!(["title", "body"])),
                declared("carve.tabs", json!(["tabs"])), declared("carve.tab", json!(["title", "body"]))]});
        let report = call(&json!({"call": "renderWithDiagnostics", "tree": tree,
            "options": options(&[name], false)}));
        let html = report["html"].as_str().expect("HTML");
        assert!(html.contains("<p>inside</p>"), "{name}: {report}");
        assert!(!html.contains("{{"), "{name}: {html}");
    }
}

#[test]
fn an_inline_node_with_the_name_of_a_block_extension_writes_its_fallback() {
    let text = json!([{"type": "text", "value": "z"}]);
    let node = json!({"type": "inline_extension", "name": "carve.details", "version": "1",
        "children": [], "slots": {"title": text, "body": []}, "fallback": text});
    let tree = json!({"type": "document", "astVersion": "3.0",
        "extensions": [{"name": "carve.details", "version": "1", "required": false,
            "slots": ["title", "body"]}],
        "children": [{"type": "paragraph", "children": [node]}]});
    let report = call(&json!({"call": "renderWithDiagnostics", "tree": tree,
        "options": options(&["carve.details"], false)}));
    assert_eq!(report["html"], "<p>z</p>");
    assert_eq!(
        report["diagnostics"][0]["code"],
        "extension-renderer-failed"
    );
}
