//! Comments, raw blocks, frontmatter and figures in both editor shapes: text as the `value` attribute and the image line
//! as `carveMedia`, or text as content and the image line as a paragraph.

use carve::api::prosemirror::{
    ProseMirrorOptions, carve_type_for, from_prosemirror, to_prosemirror,
};
use carve::api::{Carve, TreeReadOptions, WriteOptions, decode_tree, encode_tree};
use serde_json::{Value, json};

fn convert(doc: &Value) -> String {
    let carve = Carve::new();
    let saved = from_prosemirror(&carve, doc, &ProseMirrorOptions::default()).expect("save");
    assert!(saved.ignored.is_empty(), "{doc}");
    carve
        .write(&saved.tree, &WriteOptions::default())
        .expect("write")
}

fn doc(content: &Value) -> Value {
    json!({"type": "doc", "content": content})
}

fn text(value: &str) -> Value {
    json!([{"type": "text", "text": value}])
}

#[test]
fn the_text_of_a_source_block_is_read_from_either_place() {
    for (ty, carve, value, source) in [
        ("carveComment", json!({"form": "line"}), "note", "%% note\n"),
        (
            "carveComment",
            json!({"form": "block"}),
            "a\nb",
            "%%%\na\nb\n%%%\n",
        ),
        (
            "carveRawBlock",
            json!({"format": "html"}),
            "<b>x</b>\n",
            "```=html\n<b>x</b>\n```\n",
        ),
        (
            "carveFrontmatter",
            json!({"format": "yaml"}),
            "title: T\n",
            "---\ntitle: T\n---\n",
        ),
    ] {
        for node in [
            json!({"type": ty, "attrs": {"value": value, "carve": carve}}),
            json!({"type": ty, "attrs": {"carve": carve}, "content": text(value)}),
            json!({"type": ty, "attrs": {"value": null, "carve": carve}, "content": text(value)}),
            json!({"type": ty, "attrs": {"value": value, "carve": carve}, "content": text("old")}),
        ] {
            assert_eq!(convert(&doc(&json!([node]))), source, "{node}");
        }
    }
}

#[test]
fn positions_count_the_blank_text_before_an_image() {
    let content = json!([
        {"type": "text", "text": " "},
        {"type": "image", "attrs": {"src": "a.png", "alt": "a"}},
        {"type": "carveSoftBreak"},
        {"type": "carveInline", "attrs": {"carve": {"type": "comment", "form": "line", "value": "c"}}},
    ]);
    let paragraph = doc(&json!([{"type": "paragraph", "content": content}]));
    let saved = from_prosemirror(&Carve::new(), &paragraph, &ProseMirrorOptions::default());
    let saved = saved.expect("save");
    for (tree, editor) in [(0, 1), (1, 2), (2, 3)] {
        assert_eq!(
            saved.pointer_for(&format!("/children/0/children/{tree}")),
            Some(format!("/content/0/content/{editor}").as_str())
        );
    }
}

#[test]
fn a_value_kept_with_the_tree_fields_is_read_last() {
    let comment = |attrs: Value| doc(&json!([{"type": "carveComment", "attrs": attrs}]));
    let carve = json!({"form": "line", "value": "kept"});
    assert_eq!(convert(&comment(json!({"carve": carve}))), "%% kept\n");
    assert_eq!(
        convert(&comment(json!({"value": "", "carve": carve}))),
        "%%\n"
    );
    let wrong = comment(json!({"carve": {"form": "line", "value": 123}}));
    assert!(from_prosemirror(&Carve::new(), &wrong, &ProseMirrorOptions::default()).is_err());
}

#[test]
fn a_value_that_is_no_string_is_reported() {
    let comment = json!({"type": "carveComment", "attrs": {"value": 123}, "content": text("note")});
    let carve = Carve::new();
    let saved = from_prosemirror(
        &carve,
        &doc(&json!([comment])),
        &ProseMirrorOptions::default(),
    )
    .expect("save");
    assert_eq!(
        carve
            .write(&saved.tree, &WriteOptions::default())
            .expect("write"),
        "%% note\n"
    );
    let ignored: Vec<_> = saved
        .ignored
        .iter()
        .map(|i| (i.path.as_str(), i.attribute.as_str(), &i.value))
        .collect();
    assert_eq!(ignored, [("/content/0", "value", &json!(123))]);
}

#[test]
fn an_edited_source_block_can_be_written() {
    for (ty, carve, value, source) in [
        ("carveComment", Value::Null, "new", "%% new\n"),
        ("carveComment", json!({"form": null}), "new", "%% new\n"),
        ("carveComment", Value::Null, "a\nb", "%%%\na\nb\n%%%\n"),
        ("carveComment", json!({"form": "line"}), "a  ", "%% a\n"),
        (
            "carveComment",
            json!({"form": "line"}),
            "a\nb",
            "%%%\na\nb\n%%%\n",
        ),
        (
            "carveRawBlock",
            json!({"format": "html"}),
            "<b>",
            "```=html\n<b>\n```\n",
        ),
        (
            "carveRawBlock",
            json!({"format": "html"}),
            "",
            "```=html\n```\n",
        ),
        (
            "carveFrontmatter",
            json!({"format": "yaml"}),
            "title: T",
            "---\ntitle: T\n---\n",
        ),
    ] {
        let node = json!({"type": ty, "attrs": {"value": value, "carve": carve}});
        assert_eq!(convert(&doc(&json!([node]))), source, "{node}");
    }
}

#[test]
fn a_loaded_source_block_keeps_its_value() {
    let carve = Carve::new();
    for block in [
        json!({"type": "comment", "form": "line", "value": "a  "}),
        json!({"type": "comment", "form": "line", "value": "a\nb"}),
        json!({"type": "comment", "form": "braced", "value": "a\nb"}),
        json!({"type": "raw_block", "format": "html", "value": "<b>"}),
        json!({"type": "frontmatter", "format": "yaml", "value": "a: b"}),
    ] {
        let tree = json!({"type": "document", "astVersion": "3.0", "children": [block]});
        let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default()).expect("tree");
        let loaded = to_prosemirror(&tree, &ProseMirrorOptions::default()).expect("load");
        let saved =
            from_prosemirror(&carve, &loaded.doc, &ProseMirrorOptions::default()).expect("save");
        let saved: Value = serde_json::from_str(&encode_tree(&saved.tree)).expect("json");
        assert_eq!(saved["children"], json!([block]));
    }
}

#[test]
fn an_image_with_a_braced_comment_behind_it_is_a_plain_paragraph() {
    let paragraph = json!({"type": "paragraph", "content": [
        {"type": "image", "attrs": {"src": "a.png", "alt": "a", "title": null}},
        {"type": "carveSoftBreak"},
        {"type": "carveInline", "attrs": {"carve": {"type": "comment", "form": "braced", "value": "c"}}},
    ]});
    assert_eq!(convert(&doc(&json!([paragraph]))), "![a](a.png)\n{% c %}\n");
    let carve = json!({"role": "image"});
    let loaded =
        json!({"type": "paragraph", "attrs": {"carve": carve}, "content": paragraph["content"]});
    assert_eq!(convert(&doc(&json!([loaded]))), "![a](a.png)\n{% c %}\n");

    // A caption needs the role.
    let caption =
        json!({"type": "carveCaption", "content": [{"type": "paragraph", "content": text("C")}]});
    let figure = doc(&json!([{"type": "carveCaptioned", "content": [loaded, caption]}]));
    let saved = from_prosemirror(&Carve::new(), &figure, &ProseMirrorOptions::default());
    let saved: Value =
        serde_json::from_str(&encode_tree(&saved.expect("save").tree)).expect("json");
    assert_eq!(saved["children"][0]["role"], "image");
}

#[test]
fn a_figure_holds_its_medium_in_a_media_node_or_a_paragraph() {
    let image = json!({"type": "image", "attrs": {"src": "a.png", "alt": "a", "title": null}});
    let math = json!({"type": "carveMath", "attrs": {"value": "x", "display": true}});
    let comment = |value: &str| json!({"type": "carveInline", "attrs": {"carve": {"type": "comment", "form": "line", "value": value}}});
    let soft = json!({"type": "carveSoftBreak"});
    let caption =
        json!({"type": "carveCaption", "content": [{"type": "paragraph", "content": text("C")}]});
    for (content, source) in [
        (json!([image]), "![a](a.png)\n^ C\n"),
        (json!([math]), "$$`x`\n^ C\n"),
        (
            json!([image, soft, comment("one"), soft, comment("two")]),
            "![a](a.png)\n%% one\n%% two\n^ C\n",
        ),
    ] {
        for ty in ["carveMedia", "paragraph"] {
            let figure = json!({"type": "carveCaptioned", "content": [{"type": ty, "content": content}, caption]});
            assert_eq!(convert(&doc(&json!([figure]))), source, "{ty}");
        }
    }
    assert_eq!(carve_type_for("carveMedia"), Some("paragraph"));
    assert_eq!(carve_type_for("paragraph"), Some("paragraph"));
}
