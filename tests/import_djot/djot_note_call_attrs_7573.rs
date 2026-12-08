//! Port of carve-js `import/test/djot-note-call-attrs-7573.test.ts` (carve#7573).

use carve::api::{self, ImportFormat, ImportOptions};

fn import(input: &str) -> api::Imported {
    let mut options = ImportOptions::default();
    options.from = ImportFormat::Djot;
    api::import_document(input, &options).expect("the import succeeds")
}

fn assert_source(input: &str, expected: &str) {
    let imported = import(input);
    assert_eq!(imported.source, expected, "{input}");
    assert!(
        imported.diagnostics.is_empty(),
        "{input}: {:?}",
        imported.diagnostics
    );
}

#[test]
fn keeps_role_href_and_data_footnote_ref() {
    let input = "a[^1]{role=note} b[^1]{data-footnote-ref=q}\n\n[^1]: one\n";
    assert_source(input, input);
}

#[test]
fn keeps_attributes_when_the_key_needs_a_carve_spelling() {
    assert_source(
        "n[^a %% b]{role=note}\n\n[^a %% b]: x\n",
        "n[^1]{role=note}\n\n[^1]: x\n",
    );
}

#[test]
fn image_alt_attributes_do_not_move_to_the_next_call() {
    assert_source(
        "![x[^n]{role=inside}](u) [^n]{role=outside}\n\n[^n]: note\n",
        "![x](u) [^n]{role=outside}\n\n[^n]: note\n",
    );
}

#[test]
fn table_cell_and_caption_calls_keep_their_order() {
    let input = "| a[^n]{role=cell} |\n^ c[^n]{role=cap}\n\n[^n]: x\n";
    assert_source(input, input);
}

#[test]
fn authored_keys_stay_interleaved() {
    let input = "[^n]{x=1 href=u y=2 role=r}\n\n[^n]: x\n";
    assert_source(input, input);
    let tree = api::encode_tree(&import(input).tree);
    assert!(
        tree.contains(r#""keyValues":[["x","1"],["href","u"],["y","2"],["role","r"]]"#),
        "{tree}"
    );
}

#[test]
fn folded_labels_keep_their_attributes() {
    for input in [
        "a[^a  b]{role=x}\n\n[^a  b]: one\n",
        "a[^a\tb]{role=x}\n\n[^a b]: one\n",
    ] {
        assert_source(input, "a[^a b]{role=x}\n\n[^a b]: one\n");
    }
}

#[test]
fn a_respelled_call_inside_a_note_keeps_its_attributes() {
    assert_source(
        "x\n\n[^u]: [^a %% b]{role=r}\n\n[^a %% b]: two\n",
        "x\n\n[^u]: [^2]{role=r}\n\n[^2]: two\n",
    );
    assert_source(
        "a[^a %% b]{#i role=r} b[^1]\n\n[^a %% b]: one\n\n[^1]: two\n",
        "a[^2]{#i role=r} b[^1]\n\n[^2]: one\n\n[^1]: two\n",
    );
}

#[test]
fn a_replaced_definition_gives_up_its_calls() {
    assert_source(
        "a[^n]\n\n[^n]: [^m]{role=old}\n\n[^n]: [^m]{role=new}\n\n[^m]: m\n",
        "a[^n]\n\n[^n]: [^m]{role=new}\n\n[^m]: m\n",
    );
}
