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

#[test]
fn copies_side_by_side_keep_their_files_when_a_block_comes_before_them() {
    let files: Files = &[
        ("a", "{$a}: ![A][r]\n\n[r]: /a\n"),
        ("b", "{$b}: ![B][r]\n\n[r]: /b\n"),
    ];
    let source = "[r]: /outer\n\n{{ a }}\n\n{{ b }}\n\n{{ $a }}\n\n{{ $b }}\n";
    for edit in [change_alts as fn(&mut Value), change_alts_and_insert] {
        let html = rendered(&edited(host(vec![]), edit), source, files);
        assert_eq!(images(&html), ["/a", "/b"], "{html}");
    }
}

#[test]
fn a_copy_with_the_key_and_text_of_an_image_of_the_document_keeps_its_file() {
    let files: Files = &[("q", "{$s}: ![A][r]\n\n[r]: /host\n\n[t]: /local\n")];
    let source = "![A][t]\n\n[t]: /host\n\n{{ q }}\n\n{{ $s }}\n";
    for edit in [rekey_and_strip, rekey_and_strip_all, rekey_strip_and_insert] {
        let html = rendered(&edited(host(vec![]), edit), source, files);
        assert_eq!(images(&html), ["/host", "/local"], "{html}");
    }
}

/// Gives each link definition another destination.
fn number_definitions(view: &mut Value) {
    let mut count = 0;
    each(view, &mut |fields| {
        if fields
            .get("type")
            .is_some_and(|ty| ty == "link_reference_definition")
        {
            count += 1;
            fields.insert("href".into(), json!(format!("/edited{count}")));
        }
    });
}

#[test]
fn equal_definitions_of_two_moved_files_are_edited_apart() {
    let files: Files = &[
        ("a", "{$a}: ![A][r]\n\n[r]: /u\n"),
        ("b", "{$b}: ![B][r]\n\n[r]: /u\n"),
    ];
    let source = "{{ a }}\n\n{{ b }}\n\n{{ $a }}\n\n{{ $b }}\n";
    let edits = [unwrap_includes as fn(&mut Value), number_definitions];
    for bundles in [vec![], vec![numbers()]] {
        let html = rendered(&all_edited(host(bundles), &edits), source, files);
        assert_eq!(images(&html), ["/edited1", "/edited2"], "{html}");
    }
}

fn repeat_id(view: &mut Value) {
    for _ in 0..2 {
        blocks(view).push(json!({
            "type": "paragraph",
            "attrs": {"id": "twice"},
            "children": [{"type": "text", "value": "more"}],
        }));
    }
}

#[test]
fn an_id_of_a_removed_include_does_not_hide_one_that_a_transform_repeats() {
    let files: Files = &[("q", "{$s}: ![A][r]\n\n{#own}\n[r]: /q\n")];
    for bundles in [vec![], vec![numbers()]] {
        let mut host = edited(host(vec![]), unwrap_includes);
        for bundle in bundles {
            host.register(bundle).unwrap();
        }
        let host = all_edited(host, &[repeat_id]);
        let mut options = carve::api::RenderOptions::default();
        options.includes = Some(crate::titles_8925::includes(files));
        let result = host.render_with_diagnostics("{{ q }}\n\n= Hi {{ $s }}\n", &options);
        let html = result.unwrap().html;
        assert!(!html.contains("twice"), "{html}");
    }
}

fn change_all_and_insert(view: &mut Value) {
    change_alts(view);
    strip_data_and_positions(view);
    insert_first(view);
}

fn rekey_strip_all_and_insert(view: &mut Value) {
    rekey_and_strip_all(view);
    insert_first(view);
}

#[test]
fn an_image_of_the_document_beside_a_copy_does_not_get_its_file() {
    let source = "[r]: /outer\n\n{{ q }}\n\n![D][r]\n\n{{ $s }}\n";
    let html = rendered(&edited(host(vec![]), change_all_and_insert), source, &[Q]);
    assert_eq!(images(&html), ["/outer", "/q"], "{html}");
    let files: Files = &[("q", "{$s}: ![A][r]\n\n[r]: /host\n\n[t]: /local\n")];
    for key in ["t", "u"] {
        let source =
            format!("{{{{ q }}}}\n\n[t]: /host\n\n[u]: /u\n\n![A][{key}]\n\n{{{{ $s }}}}\n");
        let html = rendered(
            &edited(host(vec![]), rekey_strip_all_and_insert),
            &source,
            files,
        );
        assert_eq!(images(&html), ["/host", "/local"], "{key}{html}");
    }
}

fn drop_first_definition(view: &mut Value) {
    let first = blocks(view)
        .iter()
        .position(|n| n["type"] == "link_reference_definition");
    blocks(view).remove(first.unwrap());
}

fn keep_all(_: &mut Value) {}

#[test]
fn a_copy_keeps_a_definition_that_a_transform_removes_after_it_moved_it() {
    let files: Files = &[
        ("a", "{$a}: ![A][r]\n\n[r]: /a\n"),
        ("b", "{$b}: ![B][r]\n\n[r]: /b\n"),
    ];
    let source = "{{ a }}\n\n{{ b }}\n\n{{ $a }}\n\n{{ $b }}\n";
    let edits = [
        unwrap_includes as fn(&mut Value),
        drop_first_definition,
        keep_all,
        keep_all,
    ];
    let html = rendered(&all_edited(host(vec![]), &edits), source, files);
    assert_eq!(images(&html), ["/a", "/b"], "{html}");
}

/// Removes the include in the first one and unwraps the second.
fn drop_nested_and_unwrap_second(view: &mut Value) {
    drop_nested(view);
    let mut first = blocks(view).remove(0);
    unwrap_includes(view);
    blocks(view).insert(0, first.take());
}

#[test]
fn an_include_in_a_note_of_a_removed_file_does_not_shift_the_moved_definitions() {
    let files: Files = &[
        ("o", "{{ q }}\n\nO\n"),
        ("q", "{$s}: ![Q][k]\n\n[k]: /q\n\n[^n]: note\n\n  {{ p }}\n"),
        ("p", "[r]: /p1\n\nP\n"),
        ("w", "{$w}: ![A][r]\n\nlong text\n\n[r]: /w\n"),
    ];
    let source = "{{ o }}\n\n{{ w }}\n\n{{ $s }}\n\n{{ $w }}\n";
    let edits = [
        drop_nested_and_unwrap_second as fn(&mut Value),
        edit_definitions,
    ];
    let html = rendered(&all_edited(host(vec![]), &edits), source, files);
    assert_eq!(images(&html), ["/q", "/edited"], "{html}");
}

#[test]
fn a_failed_transform_does_not_fail_the_next_one() {
    let files: Files = &[("q", "{$s}: ![A][r]\n\n{#own}\n[r]: /q\n")];
    let mut host = all_edited(host(vec![]), &[unwrap_includes, repeat_id]);
    host.register(numbers()).unwrap();
    let mut options = carve::api::RenderOptions::default();
    options.includes = Some(crate::titles_8925::includes(files));
    let result = host.render_with_diagnostics("{{ q }}\n\n= Hi {{ $s }}\n", &options);
    let result = result.unwrap();
    let failed = result
        .diagnostics
        .iter()
        .filter(|entry| entry.code == "extension-transform-failed");
    assert_eq!(failed.count(), 1, "{:?}", result.diagnostics);
}

fn change_alts_and_insert_after(view: &mut Value) {
    change_alts(view);
    let more = json!({"type": "paragraph", "children": [{"type": "text", "value": "more"}]});
    let images = blocks(view).len() - 2;
    blocks(view).insert(images, more);
}

#[test]
fn copies_before_an_inserted_block_keep_their_files_whatever_follows_it() {
    let files: Files = &[
        ("a", "{$a}: ![A][r]\n\n[r]: /a\n"),
        ("b", "{$b}: ![B][r]\n\n[r]: /b\n"),
    ];
    let source = "[r]: /outer\n\n{{ a }}\n\n{{ b }}\n\n{{ $a }}\n\n{{ $b }}\n\n\
                  ![C][r] ![D][r]\n\n![E][r] ![F][r] ![G][r]\n";
    let html = rendered(
        &edited(host(vec![]), change_alts_and_insert_after),
        source,
        files,
    );
    let expected = ["/a", "/b", "/outer", "/outer", "/outer", "/outer", "/outer"];
    assert_eq!(images(&html), expected, "{html}");
}

fn edit_first_definition(view: &mut Value) {
    let definition = blocks(view)
        .iter_mut()
        .find(|n| n["type"] == "link_reference_definition");
    definition.unwrap()["href"] = json!("/edited");
}

#[test]
fn an_edit_of_one_of_two_equal_moved_definitions_stays_with_it() {
    let files: Files = &[
        ("a", "{$a}: ![A][r]\n\n[r]: /u\n"),
        ("b", "{$b}: ![B][r]\n\n[r]: /u\n"),
    ];
    let source = "{{ a }}\n\n{{ b }}\n\n{{ $a }}\n\n{{ $b }}\n";
    let edits = [unwrap_includes as fn(&mut Value), edit_first_definition];
    let html = rendered(&all_edited(host(vec![]), &edits), source, files);
    assert_eq!(images(&html), ["/edited", "/u"], "{html}");
}

/// Leaves the image of the document where the copy was.
fn drop_copy_strip_and_append(view: &mut Value) {
    let copy = blocks(view).iter().position(|n| n["type"] == "paragraph");
    blocks(view).remove(copy.unwrap());
    strip_data_and_positions(view);
    let more = json!({"type": "paragraph", "children": [{"type": "text", "value": "more"}]});
    blocks(view).push(more);
}

#[test]
fn an_image_of_the_document_that_takes_the_place_of_a_copy_does_not_get_its_file() {
    let files: Files = &[("q", "{$s}: ![A][r]\n\n[r]: /q\n\n[t]: /local\n")];
    let source = "[t]: /host\n\n{{ q }}\n\n{{ $s }}\n\n![B][t]\n";
    let edits = [drop_includes as fn(&mut Value), drop_copy_strip_and_append];
    let html = rendered(&all_edited(host(vec![]), &edits), source, files);
    assert_eq!(images(&html), ["/host"], "{html}");
}

/// Changes the images in the paragraphs of the document and inserts a block at `at`.
fn change_top_alts_and_insert(view: &mut Value, at: usize) {
    strip_data(view);
    for block in blocks(view).iter_mut().filter(|n| n["type"] == "paragraph") {
        each(block, &mut |fields| {
            if fields.get("type").is_some_and(|ty| ty == "image") {
                fields.insert("alt".into(), json!("new"));
            }
        });
    }
    let more = json!({"type": "paragraph", "children": [{"type": "text", "value": "more"}]});
    blocks(view).insert(at, more);
}

fn change_and_insert_first(view: &mut Value) {
    change_top_alts_and_insert(view, 0);
}

fn change_and_insert_behind_first_copy(view: &mut Value) {
    let copy = blocks(view).iter().position(|n| n["type"] == "paragraph");
    change_top_alts_and_insert(view, copy.unwrap() + 1);
}

#[test]
fn one_inserted_block_does_not_shift_the_files_of_the_copies() {
    let files: Files = &[
        ("a", "{$a}: ![A][r]\n\n[r]: /a\n"),
        ("b", "{$b}: ![B][r]\n\n[r]: /b\n"),
        ("c", "{$c}: ![C][r]\n\n[r]: /c\n"),
    ];
    let source =
        "[r]: /outer\n\n{{ a }}\n\n{{ b }}\n\n{{ c }}\n\n{{ $a }}\n\n{{ $b }}\n\n{{ $c }}\n";
    for insert in [
        change_and_insert_first as fn(&mut Value),
        change_and_insert_behind_first_copy,
    ] {
        for edits in [&[insert][..], &[drop_includes, insert]] {
            for (tail, outer) in [("", &[][..]), ("\n![D][r]\n", &["/outer"][..])] {
                let html = rendered(
                    &all_edited(host(vec![]), edits),
                    &format!("{source}{tail}"),
                    files,
                );
                let expected = [&["/a", "/b", "/c"][..], outer].concat();
                assert_eq!(images(&html), expected, "{html}");
            }
        }
    }
    let source = "[r]: /outer\n\n{{ q }}\n\n{{ $s }}\n\n![D][r]\n";
    let html = rendered(&edited(host(vec![]), change_and_insert_first), source, &[Q]);
    assert_eq!(images(&html), ["/q", "/outer"], "{html}");
}

/// Puts the blocks of the second include, with an edited definition, before the document.
fn unwrap_second_and_edit(view: &mut Value) {
    let at = blocks(view).iter().rposition(is_include).unwrap();
    let mut include = blocks(view).remove(at);
    edit_definitions(&mut include);
    let inside = include["children"].as_array_mut().map(std::mem::take);
    blocks(view).splice(0..0, inside.unwrap());
}

#[test]
fn an_edit_of_a_moved_definition_is_not_lost_to_an_equal_one_in_an_include() {
    let files: Files = &[
        ("a", "{$a}: ![A][r]\n\n[r]: /u\n"),
        ("b", "{$b}: ![B][r]\n\n[r]: /u\n"),
    ];
    let source = "[r]: /outer\n\n{{ a }}\n\n{{ b }}\n\n{{ $a }}\n\n{{ $b }}\n";
    let html = rendered(&edited(host(vec![]), unwrap_second_and_edit), source, files);
    assert_eq!(images(&html), ["/u", "/edited"], "{html}");
}

/// Edits only the images in the paragraphs of the document, so a copy no longer equals the image in its definition.
fn change_copies_and_strip_all(view: &mut Value) {
    change_and_insert_first(view);
    strip_data_and_positions(view);
}

/// Edits every second image in the paragraphs of the document.
fn change_second_image(view: &mut Value) {
    strip_data(view);
    let mut count = 0;
    for block in blocks(view).iter_mut().filter(|n| n["type"] == "paragraph") {
        each(block, &mut |fields| {
            if fields.get("type").is_some_and(|ty| ty == "image") {
                count += 1;
                if count % 2 == 0 {
                    fields.insert("alt".into(), json!("new"));
                }
            }
        });
    }
}

#[test]
fn an_unchanged_node_keeps_its_own_file_when_an_equal_one_is_edited() {
    let files: Files = &[
        ("a", "{$a}: ![A][r]\n\n[r]: /a\n"),
        ("c", "{$c}: ![A][r] ![Z][r]\n\n[r]: /c\n"),
    ];
    let source =
        "[r]: /outer\n\n{{ a }}\n\n{{ c }}\n\n{{ $c }}\n\n{{ $a }}\n\n{{ $c }}\n\n![A][r]\n";
    for edit in [change_copies_and_strip_all, change_second_image] {
        let html = rendered(&edited(host(vec![]), edit), source, files);
        assert_eq!(
            images(&html),
            ["/c", "/c", "/a", "/c", "/c", "/outer"],
            "{html}"
        );
    }
}

fn drop_copy_and_strip_all(view: &mut Value) {
    blocks(view).remove(0);
    strip_data_and_positions(view);
}

#[test]
fn an_image_of_the_document_does_not_get_the_file_of_an_equal_removed_copy() {
    let source = "{{ $s }}\n\n![A][r]\n\n[r]: /outer\n\n{{ q }}\n";
    let html = rendered(&edited(host(vec![]), drop_copy_and_strip_all), source, &[Q]);
    assert_eq!(images(&html), ["/outer"], "{html}");
}

fn drop_and_strip(view: &mut Value) {
    drop_includes(view);
    strip_data(view);
}

fn repeat_last_and_strip(view: &mut Value) {
    let last = blocks(view).last().unwrap().clone();
    blocks(view).push(last);
    strip_data(view);
}

#[test]
fn a_copy_in_a_quote_keeps_its_file_when_the_include_is_gone_or_the_quote_is_repeated() {
    for copy in ["{{ $s }}", "> {{ $s }}", "= Hi {{ $s }}"] {
        let source = format!("[r]: /outer\n\n{{{{ q }}}}\n\n{copy}\n");
        let html = rendered(&edited(host(vec![]), drop_and_strip), &source, &[Q]);
        assert_eq!(images(&html), ["/q"], "{html}");
        let html = rendered(&edited(host(vec![]), repeat_last_and_strip), &source, &[Q]);
        assert_eq!(images(&html), ["/q", "/q"], "{html}");
    }
}

fn quote_to_div_and_edit(view: &mut Value) {
    change_alts(view);
    for block in blocks(view)
        .iter_mut()
        .filter(|n| n["type"] == "block_quote")
    {
        block["type"] = json!("div");
    }
    strip_data(view);
}

#[test]
fn an_edited_copy_keeps_its_file_when_the_block_around_it_changes_its_kind() {
    let source = "[r]: /outer\n\n{{ q }}\n\n> {{ $s }}\n";
    let html = rendered(&edited(host(vec![]), quote_to_div_and_edit), source, &[Q]);
    assert!(!html.contains("<blockquote"), "{html}");
    assert_eq!(images(&html), ["/q"], "{html}");
}

fn strip_and_repeat_last(view: &mut Value) {
    strip_data_and_positions(view);
    for block in blocks(view).iter_mut() {
        if block["type"] == "link_reference_definition" {
            block["href"] = json!("/new");
        }
    }
    let last = blocks(view).last().unwrap().clone();
    blocks(view).push(last);
}

#[test]
fn a_repeated_image_of_the_document_does_not_get_the_file_of_an_equal_copy() {
    let files: Files = &[("q", "{$s}: ![A][r]\n\n[r]: /same\n")];
    let source = "[r]: /same\n\n{{ q }}\n\n{{ $s }}\n\n![A][r]\n";
    let html = rendered(&edited(host(vec![]), strip_and_repeat_last), source, files);
    assert_eq!(images(&html), ["/same", "/new", "/new"], "{html}");
}

fn repeat_last_and_strip_the_new_one(view: &mut Value) {
    let mut last = blocks(view).last().unwrap().clone();
    strip_data(&mut last);
    blocks(view).push(last);
}

#[test]
fn a_repeated_copy_gets_the_file_of_the_original_that_kept_it() {
    let source = "[r]: /outer\n\n{{ q }}\n\n{{ $s }}\n";
    let html = rendered(
        &edited(host(vec![]), repeat_last_and_strip_the_new_one),
        source,
        &[Q],
    );
    assert_eq!(images(&html), ["/q", "/q"], "{html}");
}
