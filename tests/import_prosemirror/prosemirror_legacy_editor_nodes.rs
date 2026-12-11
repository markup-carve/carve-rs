//! Editor nodes the 0.1 bridge read and the 0.2 kit does not write: stock
//! Tiptap `mention`, the 0.1 inline names and text directly in a table cell
//! (carve#7049, carve#7057). Ported from carve-rs 0.1.14
//! `tests/import_prosemirror/prosemirror_bridge.rs`,
//! `tests/prosemirror_literal_and_comment_text_is_child_content.rs` and
//! `tests/prosemirror_table_cells_follow_the_map.rs`; the rows match
//! carve-php `tests/ProseMirror/LegacyEditorNodesTest.php`.

// ProseMirror and Tiptap are product names, not code.
#![allow(clippy::doc_markdown)]

use carve::api::prosemirror::{ProseMirrorOptions, from_prosemirror};
use carve::api::{self, RenderOptions, WriteOptions};
use serde_json::{Value, json};

fn convert(doc: &Value) -> String {
    let carve = api::Carve::new();
    let saved = from_prosemirror(&carve, doc, &ProseMirrorOptions::default()).expect("convert");
    carve
        .write(&saved.tree, &WriteOptions::default())
        .expect("convert")
}

fn ignored(doc: &Value) -> Vec<(String, String, String, Value)> {
    from_prosemirror(&api::Carve::new(), doc, &ProseMirrorOptions::default())
        .expect("save")
        .ignored
        .into_iter()
        .map(|i| (i.path, i.node_type, i.attribute, i.value))
        .collect()
}

fn paragraph(node: &Value) -> Value {
    json!({"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "ping "}, node]}]})
}

#[test]
fn a_mention_or_tag_is_named_by_its_id_then_its_label() {
    let rows: &[(&str, Value, &str)] = &[
        (
            "mention",
            json!({"id": "alice", "label": null, "mentionSuggestionChar": "@"}),
            "ping @alice\n",
        ),
        (
            "mention",
            json!({"id": "alice", "label": "alice", "mentionSuggestionChar": "@"}),
            "ping @alice\n",
        ),
        (
            "mention",
            json!({"id": "u123", "label": "Alice", "mentionSuggestionChar": "@"}),
            "ping @u123\n",
        ),
        (
            "mention",
            json!({"id": null, "label": "Alice", "mentionSuggestionChar": "@"}),
            "ping @Alice\n",
        ),
        ("mention", json!({"id": "alice"}), "ping @alice\n"),
        ("mention", json!({"label": "Alice"}), "ping @Alice\n"),
        (
            "mention",
            json!({"id": "@alice", "label": null}),
            "ping @alice\n",
        ),
        (
            "mention",
            json!({"id": "john.doe", "label": null}),
            "ping @john.doe\n",
        ),
        ("carveMention", json!({"id": "alice"}), "ping @alice\n"),
        (
            "carveTag",
            json!({"id": "release", "label": null}),
            "ping #release\n",
        ),
        (
            "carveTag",
            json!({"id": "release", "label": "Release"}),
            "ping #release\n",
        ),
        (
            "mention",
            json!({"id": "Lea Thompson", "label": null}),
            "ping \\@Lea Thompson\n",
        ),
        (
            "mention",
            json!({"id": "a.", "label": null}),
            "ping \\@a.\n",
        ),
        (
            "carveTag",
            json!({"id": "big release", "label": null}),
            "ping \\#big release\n",
        ),
        (
            "mention",
            json!({"id": null, "label": null, "mentionSuggestionChar": "@"}),
            "ping\n",
        ),
        ("carveTag", json!({}), "ping\n"),
    ];
    for (ty, attrs, source) in rows {
        let doc = paragraph(&json!({"type": ty, "attrs": attrs}));
        assert_eq!(convert(&doc), *source, "{ty} {attrs}");
    }
}

#[test]
fn the_stock_mention_renders_as_a_mention() {
    let source = convert(&paragraph(
        &json!({"type": "mention", "attrs": {"id": "alice"}}),
    ));
    assert_eq!(
        api::render(source.as_str(), &RenderOptions::default()).expect("render"),
        "<p>ping <span class=\"mention\"><strong>@alice</strong></span></p>"
    );
}

#[test]
fn a_label_the_name_does_not_carry_is_reported() {
    let doc = paragraph(&json!({"type": "mention", "attrs": {
        "id": "u123", "label": "Alice", "mentionSuggestionChar": "@", "data-team": "core",
    }}));
    let path = "/content/0/content/1".to_string();
    let mut got = ignored(&doc);
    got.sort_by(|a, b| a.2.cmp(&b.2));
    assert_eq!(
        got,
        vec![
            (
                path.clone(),
                "mention".into(),
                "data-team".into(),
                json!("core")
            ),
            (path, "mention".into(), "label".into(), json!("Alice")),
        ]
    );
}

#[test]
fn an_id_the_grammar_rejects_beside_a_label_writes_the_label_and_reports_the_id() {
    let doc = paragraph(&json!({"type": "mention", "attrs": {"id": "u 1", "label": "Lea"}}));
    assert_eq!(convert(&doc), "ping \\@Lea\n");
    assert_eq!(
        ignored(&doc),
        vec![(
            "/content/0/content/1".into(),
            "mention".into(),
            "id".into(),
            json!("u 1")
        )]
    );
}

#[test]
fn both_literal_and_comment_forms_read_back() {
    let current = json!([
        {"type": "carveLiteral", "content": [{"type": "text", "text": "A B"}]},
        {"type": "text", "text": " and"},
        {"type": "carveCommentInline", "attrs": {"block": false, "delimited": false}, "content": [{"type": "text", "text": "note"}]},
    ]);
    let legacy = json!([
        {"type": "carveLiteral", "attrs": {"content": "A B"}},
        {"type": "text", "text": " and"},
        {"type": "carveCommentInline", "attrs": {"block": false, "content": "note", "delimited": false}},
    ]);
    for content in [current, legacy] {
        let doc = json!({"type": "doc", "content": [{"type": "paragraph", "content": content}]});
        assert_eq!(convert(&doc), "!`A B` and %% note\n");
        assert_eq!(ignored(&doc), Vec::<(String, String, String, Value)>::new());
    }
}

#[test]
fn a_delimited_comment_keeps_its_braced_form() {
    let doc = paragraph(
        &json!({"type": "carveCommentInline", "attrs": {"delimited": true, "content": "n"}}),
    );
    let saved =
        from_prosemirror(&api::Carve::new(), &doc, &ProseMirrorOptions::default()).expect("tree");
    let tree: Value = serde_json::from_str(&api::encode_tree(&saved.tree)).expect("JSON tree");
    let comment = &tree["children"][0]["children"][1];
    assert_eq!(comment["type"], "comment");
    assert_eq!(comment["form"], "braced");
    assert_eq!(comment["value"], "n");
}

#[test]
fn text_directly_in_a_cell_reads_as_the_cell_paragraph() {
    let doc = json!({"type": "doc", "content": [{"type": "table", "content": [
        {"type": "tableRow", "content": [{"type": "tableCell", "content": [{"type": "text", "text": "x"}]}]},
    ]}]});
    let source = convert(&doc);
    assert_eq!(source, "| x |\n");
    assert_eq!(
        api::render(source.as_str(), &RenderOptions::default()).expect("render"),
        "<table>\n  <tbody>\n    <tr><td>x</td></tr>\n  </tbody>\n</table>"
    );
}

#[test]
fn the_earlier_cell_shape_still_reads() {
    let cell = |ty: &str, text: &str| json!({"type": ty, "attrs": {"colspan": 1, "rowspan": 1}, "content": [{"type": "text", "text": text}]});
    let doc = json!({"type": "doc", "content": [{"type": "table", "content": [
        {"type": "tableRow", "content": [cell("tableHeader", "a"), cell("tableHeader", "b")]},
        {"type": "tableRow", "content": [
            cell("tableCell", "x"),
            {"type": "tableCell", "content": [
                {"type": "text", "text": "y"},
                {"type": "text", "text": "b", "marks": [{"type": "bold"}]},
            ]},
        ]},
    ]}]});
    assert_eq!(convert(&doc), "|= a |= b |\n| x | y{*b*} |\n");
    let report =
        from_prosemirror(&api::Carve::new(), &doc, &ProseMirrorOptions::default()).expect("save");
    assert_eq!(
        report.pointer_for("/children/0/children/1/children/0/children/1/children/0/children/1"),
        Some("/content/0/content/1/content/1/content/1/marks/0")
    );
}
