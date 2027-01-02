//! C2-N-092: a document transform gets no include that only resolves snippet copies, and only a node that equals a copy or
//! stands in its place keeps the file of it.

use crate::snippet_files_8925::{
    Edit, Q, drop_includes, each, edited, is_include, strip_data, strip_data_and_positions,
    unwrap_includes,
};
use crate::titles_8925::{Files, details, host, images, numbers, rendered};
use carve::api::{Carve, Extension, ExtensionDeclaration};
use serde_json::{Value, json};

/// Registers each of `edits` as a transform of its own.
fn all_edited(mut host: Carve, edits: &[fn(&mut Value)]) -> Carve {
    for (at, edit) in edits.iter().enumerate() {
        let declaration = ExtensionDeclaration::new(format!("x.edit{at}"), "1");
        host.register_extension(Extension::new(declaration).with_transform(Edit(*edit)))
            .unwrap();
    }
    host
}

fn blocks(view: &mut Value) -> &mut Vec<Value> {
    view["children"].as_array_mut().unwrap()
}

/// Gives every image the key `t`.
fn rekey(view: &mut Value) {
    each(view, &mut |fields| {
        if fields.get("type").is_some_and(|ty| ty == "image") {
            fields.insert("key".into(), json!("t"));
        }
    });
}

fn rekey_and_strip(view: &mut Value) {
    strip_data(view);
    rekey(view);
}

fn rekey_and_strip_all(view: &mut Value) {
    strip_data_and_positions(view);
    rekey(view);
}

fn insert_first(view: &mut Value) {
    let more = json!({"type": "paragraph", "children": [{"type": "text", "value": "more"}]});
    blocks(view).insert(0, more);
}

fn rekey_strip_and_insert(view: &mut Value) {
    rekey_and_strip(view);
    insert_first(view);
}

fn change_alts(view: &mut Value) {
    strip_data(view);
    each(view, &mut |fields| {
        if fields.get("type").is_some_and(|ty| ty == "image") {
            fields.insert("alt".into(), json!("new"));
        }
    });
}

fn change_alts_and_insert(view: &mut Value) {
    change_alts(view);
    insert_first(view);
}

fn change_alts_and_append(view: &mut Value) {
    change_alts(view);
    append_images(view);
}

fn append_images(view: &mut Value) {
    for alt in ["X", "Y"] {
        let image = json!({"type": "image", "alt": alt, "key": "r", "namespace": "link", "refForm": "full"});
        blocks(view).push(json!({"type": "paragraph", "children": [image]}));
    }
}

/// Puts two images of the document where the copy was.
fn replace_copy(view: &mut Value) {
    blocks(view).retain(|n| !(n["type"] == "paragraph" && n.to_string().contains("\"image\"")));
    append_images(view);
}

/// Changes the destination of every link definition.
fn edit_definitions(view: &mut Value) {
    each(view, &mut |fields| {
        if fields
            .get("type")
            .is_some_and(|ty| ty == "link_reference_definition")
        {
            fields.insert("href".into(), json!("/edited"));
        }
    });
}

fn no_include_is_left(view: &mut Value) {
    assert!(!blocks(view).iter().any(is_include), "{view}");
}

#[test]
fn a_transform_does_not_get_the_files_of_removed_includes() {
    let source = "{{ q }}\n\nHi {{ $s }}\n\n![Host][r]\n";
    for bundles in [vec![], vec![numbers()], vec![numbers(), details()]] {
        let host = all_edited(host(bundles), &[drop_includes, unwrap_includes]);
        let html = rendered(&host, source, &[Q]);
        assert_eq!(images(&html), ["/q"], "{html}");
        assert!(html.contains("![Host][r]"), "{html}");
    }
    let host = all_edited(host(vec![]), &[drop_includes, no_include_is_left]);
    let html = rendered(&host, source, &[Q]);
    assert_eq!(images(&html), ["/q"], "{html}");
}

/// The include of `q` in `p` is gone, that of `p` is there.
fn drop_nested(view: &mut Value) {
    let include = blocks(view).iter_mut().find(|n| is_include(n)).unwrap();
    let inside = include["children"].as_array_mut().unwrap();
    inside.retain(|n| !is_include(n));
}

#[test]
fn a_transform_does_not_get_the_file_of_a_nested_removed_include() {
    let files: Files = &[("p", "{{ q }}\n\n[t]: /p\n"), Q];
    let source = "{{ p }}\n\nHi {{ $s }}\n\n![Host][r]\n";
    let host = all_edited(host(vec![]), &[drop_nested, unwrap_includes]);
    let html = rendered(&host, source, files);
    assert_eq!(images(&html), ["/q"], "{html}");
    assert!(html.contains("![Host][r]"), "{html}");
}

#[test]
fn a_copy_reads_a_moved_definition_that_a_later_transform_edits() {
    let source = "{{ q }}\n\nHi {{ $s }}\n";
    for edits in [
        &[unwrap_includes as fn(&mut Value), edit_definitions][..],
        &[unwrap_includes, strip_data, edit_definitions],
    ] {
        let host = all_edited(host(vec![]), edits);
        let html = rendered(&host, source, &[Q]);
        assert_eq!(images(&html), ["/edited"], "{html}");
    }
    // The definition of a removed include is no longer in the document, so nothing edits it.
    let host = all_edited(host(vec![]), &[drop_includes, edit_definitions]);
    let html = rendered(&host, &format!("{source}\n![B][r]\n\n[r]: /q\n"), &[Q]);
    assert_eq!(images(&html), ["/q", "/edited"], "{html}");
}

#[test]
fn a_copy_with_another_key_keeps_its_file() {
    let files: Files = &[("q", "{$s}: ![A][r]\n\n[r]: /q\n\n[t]: /local\n")];
    let source = "[t]: /host\n\n{{ q }}\n\n![B][t]\n\nHi {{ $s }}\n\n![C][t]\n";
    for edit in [rekey_and_strip, rekey_and_strip_all, rekey_strip_and_insert] {
        let html = rendered(&edited(host(vec![]), edit), source, files);
        assert_eq!(images(&html), ["/host", "/local", "/host"], "{html}");
    }
}

#[test]
fn a_new_image_with_the_key_of_a_copy_is_one_of_the_document() {
    let source = "[r]: /outer\n\n{{ q }}\n\nHi {{ $s }}\n";
    let html = rendered(&edited(host(vec![]), replace_copy), source, &[Q]);
    assert_eq!(images(&html), ["/outer", "/outer"], "{html}");
    for (edit, expected) in [
        (change_alts as fn(&mut Value), &["/q"][..]),
        (change_alts_and_insert, &["/q"]),
        (change_alts_and_append, &["/q", "/outer", "/outer"]),
    ] {
        let html = rendered(&edited(host(vec![]), edit), source, &[Q]);
        assert_eq!(images(&html), expected, "{html}");
    }
}

fn rekey_and_append(view: &mut Value) {
    rekey(view);
    append_images(view);
}

fn rekey_append_and_insert(view: &mut Value) {
    rekey_and_append(view);
    insert_first(view);
}

#[test]
fn a_new_image_is_not_taken_for_a_copy_that_kept_its_file_under_another_key() {
    let same: Files = &[("q", "{$s}: ![A][r] ![B][r]\n\n[r]: /q\n\n[t]: /local\n")];
    // The second image has the new key already.
    let mixed: Files = &[("q", "{$s}: ![A][r] ![B][t]\n\n[r]: /q\n\n[t]: /local\n")];
    let source = "[r]: /outer\n\n{{ q }}\n\n{{ $s }}\n\n> {{ $s }}\n";
    for edit in [rekey_and_append, rekey_append_and_insert] {
        for files in [same, mixed] {
            let html = rendered(&edited(host(vec![]), edit), source, files);
            let expected = ["/local", "/local", "/local", "/local", "/outer", "/outer"];
            assert_eq!(images(&html), expected, "{html}");
        }
    }
}
