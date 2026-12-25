//! carve#7250: a `<br>` keeps its attributes on the `hard_break` (C2-A-027, C2-M-052), and the writer
//! leaves them out and reports `field-unspellable` (C2-I-036, C2-W-117). Ports carve-js#6056.

use carve::api::{self, Carve, ImportOptions, WriteOptions};
use serde_json::{Value, json};

fn import(html: &str) -> api::Imported {
    api::import_document(html, &ImportOptions::default()).unwrap()
}

fn children(imported: &api::Imported) -> Value {
    let tree: Value = serde_json::from_str(&api::encode_tree(&imported.tree)).unwrap();
    strip(tree["children"].clone())
}

fn strip(mut v: Value) -> Value {
    match &mut v {
        Value::Object(m) => {
            m.remove("pos");
            m.remove("segments");
            for value in m.values_mut() {
                *value = strip(value.take());
            }
        }
        Value::Array(items) => {
            for item in items.iter_mut() {
                *item = strip(item.take());
            }
        }
        _ => {}
    }
    v
}

fn codes(imported: &api::Imported) -> Vec<(String, String)> {
    imported
        .diagnostics
        .iter()
        .map(|e| {
            let at = e.path.clone().unwrap_or_else(|| e.message.clone());
            (e.code.to_string(), at)
        })
        .collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(a, b)| ((*a).to_string(), (*b).to_string()))
        .collect()
}

#[test]
fn cc_2705_keeps_the_break_attributes_and_reports_them_once() {
    let out = import("<p>a<br aria-label=\"KEPT\">b</p>");
    assert_eq!(
        children(&out),
        json!([{"type": "paragraph", "children": [
            {"type": "text", "value": "a"},
            {"type": "hard_break", "attrs": {"keyValues": [["aria-label", "KEPT"]]}},
            {"type": "text", "value": "b"},
        ]}])
    );
    assert_eq!(out.source, "a\\\nb\n");
    let entries: Vec<_> = out
        .diagnostics
        .iter()
        .map(|e| (e.code.as_str(), e.channel.as_str(), e.path.as_deref()))
        .collect();
    assert_eq!(
        entries,
        [(
            "field-unspellable",
            "render-loss",
            Some("/children/0/children/1/attrs")
        )]
    );
}

#[test]
fn id_class_and_keys_map_onto_one_attrs() {
    let out =
        import("<p>a<br aria-label=\"K\" title=\"t\" id=\"i\" class=\"c\" data-x=\"x\">b</p>");
    assert_eq!(
        children(&out)[0]["children"][1],
        json!({"type": "hard_break", "attrs": {"id": "i", "classes": ["c"],
            "keyValues": [["aria-label", "K"], ["title", "t"], ["data-x", "x"]]}})
    );
    assert_eq!(out.source, "a\\\nb\n");
    assert_eq!(
        codes(&out),
        pairs(&[("field-unspellable", "/children/0/children/1/attrs")])
    );
}

#[test]
fn event_handler_is_dropped_beside_kept_attributes() {
    let out = import("<p>a<br title=\"one\" onclick=\"x()\">b<br title=\"two\">c</p>");
    assert_eq!(out.source, "a\\\nb\\\nc\n");
    assert_eq!(
        codes(&out),
        pairs(&[
            (
                "import-attribute-dropped",
                "Attribute onclick dropped: an event handler"
            ),
            ("field-unspellable", "/children/0/children/1/attrs"),
            ("field-unspellable", "/children/0/children/3/attrs"),
        ])
    );
}

#[test]
fn break_attributes_are_left_out_in_containers() {
    for (html, source, path) in [
        (
            "<h2>a<br title=\"x\">b</h2>",
            "== a\\\n   b\n",
            "/children/0/children/1/attrs",
        ),
        (
            "<blockquote><p>a<br title=\"x\">b</p></blockquote>",
            "> a\\\n> b\n",
            "/children/0/children/0/children/1/attrs",
        ),
        (
            "<ul><li>a<br title=\"x\">b</li></ul>",
            "- a\\\n  b\n",
            "/children/0/children/0/children/0/children/1/attrs",
        ),
    ] {
        let out = import(html);
        assert_eq!(out.source, source, "{html}");
        let kept: Vec<_> = codes(&out)
            .into_iter()
            .filter(|(code, _)| code != "import-whitespace-normalized")
            .collect();
        assert_eq!(kept, pairs(&[("field-unspellable", path)]), "{html}");
    }
}

#[test]
fn cell_breaks_keep_their_attributes_and_report_them_at_the_write() {
    let out =
        import("<table><tr><td>a<br title=\"x\">b<em>c<br class=\"z\">d</em></td></tr></table>");
    assert_eq!(out.source, "| a\\ |\n+ b{/c/}\\ |\n+ /d/ |\n");
    let cell = "/children/0/children/0/children/0/children/0/children/0/children";
    assert_eq!(
        codes(&out),
        pairs(&[
            ("field-unspellable", &format!("{cell}/1/attrs")),
            ("structure-unspellable", &format!("{cell}/3")),
            ("field-unspellable", &format!("{cell}/3/children/1/attrs")),
        ])
    );
}

#[test]
fn a_break_dropped_at_the_start_of_a_cell_reports_its_attributes() {
    let out = import("<table><tr><td><br title=\"x\">b</td></tr></table>");
    assert_eq!(out.source, "| b |\n");
    let messages: Vec<_> = out
        .diagnostics
        .iter()
        .map(|e| (e.code.as_str(), e.message.as_str()))
        .collect();
    assert_eq!(
        messages,
        [
            (
                "import-whitespace-normalized",
                "HTML table cell line break read as a space"
            ),
            ("import-attribute-dropped", "Attribute title of br dropped"),
        ]
    );
}

#[test]
fn line_block_keeps_a_kept_break_and_reports_a_separator() {
    let out = import(
        "<div class=\"line-block\" data-carve-line-block=\"\"><p>a<br title=\"x\">b<br id=\"y\"></p></div>",
    );
    assert_eq!(out.source, "::: |\na\nb\\\n:::\n");
    assert_eq!(
        children(&out)[0]["children"][1]["children"][1],
        json!({"type": "hard_break", "attrs": {"id": "y"}})
    );
    assert_eq!(
        codes(&out),
        pairs(&[
            ("import-attribute-dropped", "Attribute title of br dropped"),
            (
                "field-unspellable",
                "/children/0/children/1/children/1/attrs"
            ),
        ])
    );
}

#[test]
fn a_break_trimmed_at_the_block_end_reports_its_attributes() {
    let out = import("<p>a<br aria-label=\"K\" class=\"c\"></p>");
    assert_eq!(out.source, "a\n");
    let messages: Vec<_> = out
        .diagnostics
        .iter()
        .map(|e| (e.code.as_str(), e.message.as_str()))
        .collect();
    assert_eq!(
        messages,
        [
            (
                "import-whitespace-normalized",
                "Whitespace at the edge of a block removed"
            ),
            ("import-attribute-dropped", "Attribute class of br dropped"),
            (
                "import-attribute-dropped",
                "Attribute aria-label of br dropped"
            ),
        ]
    );
}

#[test]
fn a_cell_break_inside_code_is_not_reported() {
    let out = import(
        "<table><tr><td>a<br title=\"x\"><code>c<br title=\"y\">d</code>b</td></tr></table>",
    );
    let of_code = |code: &str| -> Vec<_> {
        let found = out.diagnostics.iter().filter(|e| e.code == code);
        found.map(|e| e.path.clone().unwrap_or_default()).collect()
    };
    assert!(of_code("import-attribute-dropped").is_empty());
    let cell = "/children/0/children/0/children/0/children/0/children/0/children";
    assert_eq!(of_code("field-unspellable"), [format!("{cell}/1/attrs")]);
}

#[test]
fn a_trimmed_break_is_reported_at_its_br() {
    let out = import("<p>a<br title=\"x\"> </p>");
    assert_eq!(out.source, "a\n");
    let dropped: Vec<_> = out
        .diagnostics
        .iter()
        .filter(|e| e.code == "import-attribute-dropped")
        .map(|e| (e.message.as_str(), e.foreign_type.as_deref()))
        .collect();
    assert_eq!(dropped, [("Attribute title of br dropped", Some("br"))]);
}

#[test]
fn no_host_atoms_leave_their_attributes_out() {
    let fields = [
        ("attrs", json!({"keyValues": [["aria-label", "K"]]})),
        ("attrs", json!({"id": "i", "classes": ["c"]})),
        ("lang", json!("de")),
    ];
    for (source, written) in [
        ("a\\\nb", "a\\\nb\n"),
        ("a\nb", "a\nb\n"),
        ("a @bob b", "a @bob b\n"),
        ("a #bob b", "a #bob b\n"),
        ("a ... b", "a ... b\n"),
        ("a {% x %} b", "a {% x %} b\n"),
        ("a `<b>`{=html} b", "a `<b>`{=html} b\n"),
    ] {
        for (field, value) in &fields {
            let tree = api::parse(source, &api::ParseOptions::default()).unwrap();
            let mut doc = strip(serde_json::from_str(&api::encode_tree(&tree)).unwrap());
            let inlines = doc["children"][0]["children"].as_array_mut().unwrap();
            let at = inlines.iter().position(|c| c["type"] != "text").unwrap();
            inlines[at][*field] = value.clone();
            let tree =
                api::decode_tree(&doc.to_string(), &api::TreeReadOptions::default()).unwrap();
            let out = Carve::new()
                .write_with_diagnostics(&tree, &WriteOptions::default())
                .unwrap();
            assert_eq!(out.source, written, "{source:?} {field}");
            let entries: Vec<_> = out
                .diagnostics
                .iter()
                .map(|e| (e.code.to_string(), e.path.clone().unwrap_or_default()))
                .collect();
            assert_eq!(
                entries,
                [(
                    "field-unspellable".to_string(),
                    format!("/children/0/children/{at}/{field}")
                )],
                "{source:?} {field}"
            );
        }
    }
}
