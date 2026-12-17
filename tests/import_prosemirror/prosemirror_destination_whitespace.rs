//! C2-I-067, C2-M-050: whitespace in the address of an editor link or image is spelled as an import spells it.

use carve::api::prosemirror::{ProseMirrorOptions, from_prosemirror, to_prosemirror};
use carve::api::{Carve, ParseOptions, WriteOptions};
use serde_json::{Value, json};

fn saved(inline: &Value) -> String {
    let doc = json!({"type": "doc", "content": [{"type": "paragraph", "content": [inline]}]});
    let carve = Carve::new();
    let import = from_prosemirror(&carve, &doc, &ProseMirrorOptions::default()).expect("save");
    carve
        .write(&import.tree, &WriteOptions::default())
        .expect("write")
}

#[test]
fn whitespace_in_a_destination_is_trimmed_and_encoded() {
    for (given, want) in [
        ("/o b", "/o%20b"),
        ("/o\tb", "/o%09b"),
        ("/o\nb", "/o%0Ab"),
        ("/o\r\nb", "/o%0D%0Ab"),
        (" \n/a\t ", "/a"),
        ("/a b%20", "/a%20b%20"),
        ("/o%20b", "/o%20b"),
        ("/o\u{a0}b", "/o\u{a0}b"),
        ("/o\rb", "/o\rb"),
        (" ", ""),
    ] {
        let mark = json!({"type": "link", "attrs": {"href": given}});
        let link = json!({"type": "text", "text": "t", "marks": [mark]});
        assert_eq!(saved(&link), format!("[t]({want})\n"), "{given:?}");
        let image = json!({"type": "image", "attrs": {"src": given, "alt": "x"}});
        assert_eq!(saved(&image), format!("![x]({want})\n"), "{given:?}");
    }
}

#[test]
fn a_parsed_address_is_saved_as_loaded() {
    let carve = Carve::new();
    let options = ProseMirrorOptions::default();
    for source in [
        "[t](/a\rb)\n",
        "[t][r]\n\n[r]: /a\rb\n",
        "{id=\"a b\"}\n= Head\n\n[Head][] and [t][Head]\n",
    ] {
        let tree = carve
            .parse(source, &ParseOptions::default())
            .expect("parse");
        let doc = to_prosemirror(&tree, &options).expect("load");
        let import = from_prosemirror(&carve, &doc.doc, &options).expect("save");
        let written = carve
            .write(&import.tree, &WriteOptions::default())
            .expect("write");
        assert_eq!(written, source);
    }
}

#[test]
fn two_spellings_of_one_address_are_one_link() {
    let carve = Carve::new();
    let options = ProseMirrorOptions::default();
    let tree = carve
        .parse("[ab](my%20page)\n", &ParseOptions::default())
        .expect("parse");
    let loaded = to_prosemirror(&tree, &options).expect("load");
    let mut doc = serde_json::to_value(&loaded.doc).expect("JSON");
    let mut first = doc["content"][0]["content"][0].clone();
    let mut second = first.clone();
    first["text"] = json!("a");
    second["text"] = json!("b");
    second["marks"][0]["attrs"]["href"] = json!("my page");
    doc["content"][0]["content"] = json!([first, second]);
    let import = from_prosemirror(&carve, &doc, &options).expect("save");
    let written = carve
        .write(&import.tree, &WriteOptions::default())
        .expect("write");
    assert_eq!(written, "[ab](my%20page)\n");
}
