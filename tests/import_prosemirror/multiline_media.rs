//! An editor change can turn a block image or display math line into an ordinary paragraph.
use carve::api::prosemirror::{ProseMirrorOptions, from_prosemirror, to_prosemirror};
use carve::api::{Carve, ParseOptions, WriteOptions};

#[test]
fn multiline_edits_follow_the_container() {
    let carve = Carve::new();
    let options = ProseMirrorOptions::default();
    for (input, expected) in [
        ("![aLFb](/u)", "![a\nb](/u)"),
        ("> ![aLFb](/u)", "> ![a\n> b](/u)"),
        ("- ![aLFb](/u)", "- ![a\n  b](/u)"),
        ("![aLFb](/u)\n^ C", "![a  b](/u)\n^ C"),
        ("|= h |\n| ![aLFb](/u) |", "|= h |\n| ![a  b](/u) |"),
        ("x ![aLFb](/u)", "x ![a\nb](/u)"),
        ("$$`aLFb`", "$$`a\nb`"),
    ] {
        let tree = carve.parse(input, &ParseOptions::default()).expect("parse");
        let loaded = to_prosemirror(&tree, &options).expect("load");
        let edit = if input.starts_with('$') {
            r"\r\n"
        } else {
            r" \r\n\t\n "
        };
        let doc = loaded.json().replace("LF", edit);
        let saved = from_prosemirror(&carve, &doc, &options).expect("save");
        assert!(saved.ignored.is_empty());
        let source = carve
            .write(&saved.tree, &WriteOptions::default())
            .expect("write");
        assert_eq!(source, format!("{expected}\n"));
    }
}

#[test]
fn media_edits_keep_escaped_spaces_and_drop_blank_siblings() {
    let carve = Carve::new();
    let options = ProseMirrorOptions::default();
    let doc = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":" "},{"type":"image","attrs":{"src":"/u","alt":"a\\ \nb"}}]}]}"#;
    let saved = from_prosemirror(&carve, doc, &options).expect("save");
    let source = carve
        .write(&saved.tree, &WriteOptions::default())
        .expect("write");
    assert_eq!(source, "![a\\ \nb](/u)\n");
}

#[test]
fn captioned_math_still_has_the_role_its_caption_requires() {
    let carve = Carve::new();
    let options = ProseMirrorOptions::default();
    let tree = carve
        .parse("$$`aLFb`\n^ C", &ParseOptions::default())
        .expect("parse");
    let doc = to_prosemirror(&tree, &options)
        .expect("load")
        .json()
        .replace("LF", r"\n");
    from_prosemirror(&carve, &doc, &options).expect("valid captioned tree");
}
