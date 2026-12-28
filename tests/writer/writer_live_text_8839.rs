//! C2-W-088, C2-W-112: text behind a node that the writer joins, drops or moves stays text (carve#8839).
use crate::tree_losses::{FIELD, NODE, block, check, comment, text};
use carve::api::{self, Carve, ImportOptions, TreeReadOptions, WriteOptions, decode_tree};
use serde_json::{Value, json};

const PAYLOADS: [&str; 6] = [
    "{=html}",
    "{=latex}",
    "{.x}",
    "{#x}",
    "{onclick=x}",
    "](javascript:x)",
];

fn code(value: &str) -> Value {
    json!({"type": "code", "value": value})
}

fn math(value: &str) -> Value {
    json!({"type": "math", "display": false, "value": value})
}

/// The source of a paragraph of `inlines`, and its parse as JSON.
fn read_back(inlines: &[Value]) -> (String, String) {
    let tree = json!({"type": "document", "astVersion": "3.0",
        "children": [block("paragraph", &json!(inlines))]});
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default()).expect("a valid tree");
    let written = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("the tree is written");
    let read = Carve::new()
        .parse(&written.source, &api::ParseOptions::default())
        .expect("the source is read");
    let read = api::encode_tree(&read);
    (written.source, read)
}

#[test]
fn imported_text_behind_joined_code_stays_text() {
    let html = "<p><code>a</code><code>&lt;script&gt;x&lt;/script&gt;</code>{=html}</p>";
    let imported = api::import_document(html, &ImportOptions::default()).expect("import succeeds");
    assert_eq!(imported.source, "`a<script>x</script>`\\{=html}\n");
    let losses: Vec<_> = imported
        .diagnostics
        .iter()
        .map(|loss| (loss.code.to_string(), loss.path.clone()))
        .collect();
    let second = Some("/children/0/children/1".to_string());
    assert_eq!(losses, [(NODE.to_string(), second)]);
}

#[test]
fn supplied_text_behind_joined_code_stays_text() {
    for (value, source) in [
        ("{=html}", "`a<b>`\\{=html}\n"),
        ("{.x}", "`a<b>`\\{.x}\n"),
        ("*y*", "`a<b>`\\*y*\n"),
    ] {
        let paragraph = block("paragraph", &json!([code("a"), code("<b>"), text(value)]));
        check(&[paragraph], source, &[(NODE, "/0/1")]).expect("the tree is written");
    }
}

#[test]
fn code_joined_with_raw_content_stays_code() {
    let raw = json!({"type": "raw_inline", "format": "html", "value": "<b>"});
    let paragraph = block("paragraph", &json!([code("q"), raw]));
    check(&[paragraph], "`q``<b>`\\{=html}\n", &[(NODE, "/0/0")]).expect("the tree is written");
}

#[test]
fn text_behind_a_lost_node_stays_text() {
    let cited = json!([{"type": "citation", "key": "a", "namespace": "citation"}]);
    let citation = |raw: &str| json!({"type": "citation_group", "raw": raw, "children": cited});
    let caps = block("small_caps", &json!([code("a")]));
    let hosts = [
        vec![code("a"), code("b")],
        vec![code("a"), code("b"), code("c")],
        vec![code("a"), text(""), code("b")],
        vec![code("a"), block("emphasis", &json!([])), code("b")],
        vec![math("a"), math("a")],
        vec![caps.clone()],
        vec![caps, code("b")],
        vec![code("a"), code("b"), comment("line", "c")],
        vec![text("["), code("a"), code("b")],
        vec![text("["), comment("braced", "")],
        vec![citation("[@a]")],
        vec![citation("`a`")],
        vec![code("a\n\nb")],
    ];
    for host in hosts {
        for payload in PAYLOADS {
            let (first, rest) = payload.split_at(1);
            let (second, third) = rest.split_at(2);
            for parts in [vec![payload], vec![first, rest], vec![first, second, third]] {
                let mut inlines = host.clone();
                inlines.extend(parts.into_iter().map(text));
                let (source, read) = read_back(&inlines);
                for kind in ["\"raw_inline\"", "\"link\"", "\"attrs\"", "\"href\""] {
                    assert!(!read.contains(kind), "{source}");
                }
            }
        }
    }
}

#[test]
fn text_that_repeats_a_construct_takes_the_backslash() {
    let code = "<p><code>a</code><code>b</code>";
    let table = "<table><tr><td><strong class=\"x\">a<br>b</strong></td></tr></table>";
    for (html, source) in [
        (
            format!("{code}{{.x}}</p><p><code class=\"x\">z</code></p>"),
            "`ab`\\{.x}\n\n`z`{.x}\n",
        ),
        (
            format!("{code}[[c](u)](v)</p><p><a href=\"u\">z</a></p>"),
            "`ab`\\[\\[c](u)](v)\n\n[z](u)\n",
        ),
        (
            format!("{table}{code}{{.x}}</p>"),
            "| *a*{.x}\\ |\n+ *b*{.x} |\n\n`ab`\\{.x}\n",
        ),
    ] {
        let imported = api::import_document(&html, &ImportOptions::default());
        assert_eq!(imported.expect("import succeeds").source, source);
    }
}

#[test]
fn both_fences_of_a_raw_block_in_a_value_stay_text() {
    let value = math("a\n\n```=html\n<b>\n```\nz");
    let blocks = [
        block("paragraph", &json!([value])),
        block("paragraph", &json!([text("q")])),
    ];
    let source = "$`a\n\n\\```=html\n<b>\n\\```\nz`\n\nq\n";
    check(&blocks, source, &[(NODE, "/0/0")]).expect("the tree is written");
}

#[test]
fn text_beside_a_lost_include_stays_text() {
    let include = json!({"type": "include", "path": "a\nb"});
    let blocks = [
        include,
        block("paragraph", &json!([text("a\n\n{{ x.crv }}")])),
    ];
    let losses = [(FIELD, "/0/path"), (FIELD, "/1/0/value")];
    let source = "{{ a\nb }}\n\na\n\n\\{{ x.crv }}\n";
    check(&blocks, source, &losses).expect("the tree is written");
}

#[test]
fn deeply_nested_text_stays_text() {
    for open in ["[", "!["] {
        let nested = format!("{}z{}", open.repeat(300), "](u)".repeat(300));
        let (_, read) = read_back(&[code("a"), code("b"), text(&nested)]);
        assert!(!read.contains("\"link\"") && !read.contains("\"image\""));
    }
}

#[test]
fn a_value_with_a_blank_line_stays_text() {
    let literal = json!({"type": "literal_inline", "value": "a\n\n[q](u){.v}"});
    for node in [math("a\n\n[q](u){.v}"), literal] {
        let (source, read) = read_back(&[node]);
        for kind in ["\"link\"", "\"attrs\"", "\"href\""] {
            assert!(!read.contains(kind), "{source}");
        }
    }
}

#[test]
fn what_the_tree_holds_stays() {
    let raw = json!({"type": "raw_inline", "format": "html", "value": "<i>"});
    let link = json!({"type": "link", "href": "u", "children": [text("t")]});
    let marked = json!({"type": "code", "value": "b", "attrs": {"classes": ["x"]}});
    let (source, _) = read_back(&[raw, text(" "), link, text(" "), code("a"), marked]);
    assert!(source.starts_with("`<i>`{=html} [t](u) "), "{source}");
    assert!(!source.contains('\\'), "{source}");
}

/// The template of a definition holds source that an import reads.
#[test]
fn text_in_a_snippet_template_stays_text() {
    let children = json!([text("["), code("a"), code("b"), text("[a](b\u{a0}c)")]);
    let tree = json!({"type": "document", "astVersion": "3.0", "children": [
        {"type": "snippet_definition", "name": "s", "children": children},
        block("paragraph", &json!([{"type": "snippet_use", "mode": "inline", "name": "s"}])),
    ]});
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default()).expect("a valid tree");
    let mut options = api::RenderOptions::default();
    options.roundtrip = true;
    let html = api::render_tree(&tree, &options).expect("the tree renders");
    assert!(
        html.contains(r"\[`ab`\[a](b&nbsp;c)</template>"),
        "{}",
        html
    );
}

/// The closer of a deleted span would end the name of a raw format: `{=html-}`.
#[test]
fn a_raw_name_that_the_closer_of_a_mark_ends_stays_text() {
    let html = "<p><del><code>&lt;b&gt;</code>{=html</del></p>";
    let imported = api::import_document(html, &ImportOptions::default()).expect("import succeeds");
    assert_eq!(imported.source, "{-`<b>`\\{=html-}\n");
    assert!(imported.diagnostics.is_empty());
}

/// A target ends at the first `)`, but a link can stand in what looks like the target of an earlier `](`.
#[test]
fn a_link_in_the_target_of_an_earlier_opener_stays_text() {
    let cell = |inner: &str| {
        format!(
            "<p><code>c</code><code>d</code>{{.x}}</p><p><code class=x>z</code></p><table><tr><td class=x>a<br>b {inner}</td></tr></table>"
        )
    };
    let import = |html: &str| {
        api::import_document(html, &ImportOptions::default())
            .expect("import succeeds")
            .source
    };
    let source = import(&cell("](x[b](javascript:c)"));
    let read = Carve::new()
        .parse(&source, &api::ParseOptions::default())
        .expect("the source is read");
    let read = api::encode_tree(&read);
    assert!(!read.contains("\"href\""), "{source}\n{read}");
    let source = import(&cell(&"](".repeat(20_000)));
    assert!(source.contains("]("), "{}", source.len());
}
