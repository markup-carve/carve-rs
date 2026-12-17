use carve::api::prosemirror::{ProseMirrorOptions, from_prosemirror};
use carve::api::{Carve, WriteOptions};
use carve::api::{ParseOptions, encode_tree, prosemirror::to_prosemirror};

fn save(doc: &str) -> String {
    let carve = Carve::new();
    let saved = from_prosemirror(&carve, doc, &ProseMirrorOptions::default()).expect("save");
    carve
        .write(&saved.tree, &WriteOptions::default())
        .expect("write")
}

#[test]
fn editor_line_endings() {
    for ending in [r"\n", r"\r\n"] {
        let doc = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"aENDb"}]}]}"#;
        assert_eq!(save(&doc.replace("END", ending)), "a\nb\n");
    }
}

#[test]
fn editor_fields_and_marks() {
    let carve = Carve::new();
    for source in [
        "= aLFb",
        "[aLFb](/u)",
        "`aLFb`",
        "$`aLFb`",
        "x ![aLFb](/u) y",
        "```\naLFb\n```",
        "|= h |\n| aLFb |",
        "|= h |\n| *aLFb* |",
        "> *aLFb*",
        "aLFLFb",
    ] {
        let tree = carve
            .parse(source, &ParseOptions::default())
            .expect("parse");
        let loaded = to_prosemirror(&tree, &ProseMirrorOptions::default()).expect("load");
        let doc = serde_json::to_string(&loaded.doc).expect("JSON");
        let lf = save(&doc.replace("LF", r"\n"));
        assert_eq!(save(&doc.replace("LF", r"\r\n")), lf, "{source}");
        assert!(!lf.contains('\r'));
    }
}

#[test]
fn marks_can_separate_the_pair() {
    let doc = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a\rb"},{"type":"text","text":"\r","marks":[{"type":"bold"}]},{"type":"text","text":"\nc"}]}]}"#;
    assert_eq!(save(doc), "a\rb\nc\n");
}

#[test]
fn parsed_code_keeps_its_literal_carriage_return() {
    let carve = Carve::new();
    let options = ProseMirrorOptions::default();
    for source in ["```\na\r\r\nb\n```\n", "`a\r\r\nb`\n"] {
        let tree = carve
            .parse(source, &ParseOptions::default())
            .expect("parse");
        let loaded = to_prosemirror(&tree, &options).expect("load");
        let doc = serde_json::to_string(&loaded.doc).expect("JSON");
        assert!(doc.contains("$literalCr"));
        let saved = from_prosemirror(&carve, doc.as_str(), &options).expect("save");
        assert!(encode_tree(&saved.tree).contains(r"a\r\nb"));
    }
}

#[test]
fn removed_literal_does_not_disable_normalization() {
    let carve = Carve::new();
    let options = ProseMirrorOptions::default();
    let tree = carve
        .parse("```\na\r\r\nb\n```\n\nx\n", &ParseOptions::default())
        .expect("parse");
    let mut loaded = to_prosemirror(&tree, &options).expect("load").doc;
    let blocks = loaded.content.as_mut().expect("blocks");
    blocks.remove(0);
    blocks[0].content.as_mut().expect("inlines")[0].text = Some("foo\r\nbar".into());
    assert_eq!(
        save(&serde_json::to_string(&loaded).expect("JSON")),
        "foo\nbar\n"
    );
}

#[test]
fn removing_a_split_cr_still_validates_its_marks() {
    let doc = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"\r","marks":[{"type":"unknownMark"}]},{"type":"text","text":"\nb"}]}]}"#;
    let err = from_prosemirror(&Carve::new(), doc, &ProseMirrorOptions::default())
        .expect_err("unknown mark");
    assert!(err.to_string().contains("unknownMark"));
}
