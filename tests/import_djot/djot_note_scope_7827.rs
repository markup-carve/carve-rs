use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn note_calls_keep_attributes_when_definitions_move() {
    let input = "- [^n]: [^m]{role=inside}\n- after[^m]{role=outside}\n\n[^m]: note\n";
    let imported = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    assert_eq!(
        imported.source,
        "- %%\n- after[^m]{role=outside}\n\n[^n]: [^m]{role=inside}\n\n[^m]: note\n"
    );
    assert!(imported.diagnostics.is_empty());
}

#[test]
fn note_call_in_unspellable_unreferenced_definition_keeps_attributes() {
    let input = "[^a %% b]: [^m]{role=inside}\n\n[^m]: note\n";
    let imported = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    assert_eq!(imported.source, "[^1]: [^m]{role=inside}\n\n[^m]: note\n");
    assert!(imported.diagnostics.is_empty());
}

#[test]
fn numbered_definition_beside_unspellable_one_keeps_each_call() {
    let input = "[^a %% b]: [^m]{role=inside}\n\n[^1]: [^m]{role=other}\n\n[^m]: note\n";
    let imported = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    assert_eq!(
        imported.source,
        "[^2]: [^m]{role=inside}\n\n[^1]: [^m]{role=other}\n\n[^m]: note\n"
    );
    assert!(imported.diagnostics.is_empty());
}

#[test]
fn a_terminal_definition_and_an_undefined_note_keep_authored_calls() {
    for (input, expected) in [
        (
            "x[^a]\n\n[^a]: [^a]{role=r}\n",
            "x[^a]\n\n[^a]: [^a]{role=r}\n",
        ),
        (
            "a[^a]\n\n[^a]: [^b]{role=inside}\n",
            "a[^a]\n\n[^a]: [^b]{role=inside}\n\n[^b]: %%\n",
        ),
        (
            "x[^1]\n\n[^a %% b]: [^m]{role=inside}\n\n[^m]: note\n",
            "x[^1]\n\n[^1]: %%\n\n[^2]: [^m]{role=inside}\n\n[^m]: note\n",
        ),
        (
            "x[^1]\n\n[^a %% b]: [^m]{role=inside}\n",
            "x[^1]\n\n[^1]: %%\n\n[^2]: [^m]{role=inside}\n\n[^m]: %%\n",
        ),
    ] {
        let imported = Carve::new()
            .import_document(input, &ImportOptions::new(ImportFormat::Djot))
            .expect("Djot import succeeds");
        assert_eq!(imported.source, expected);
    }
}

#[test]
fn shared_call_labels_do_not_identify_definition_bodies() {
    let input =
        "x[^c %% d]\n\n[^a %% b]: [^m]{role=one}\n\n[^c %% d]: [^m]{role=two}\n\n[^m]: note\n";
    let imported = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    assert_eq!(
        imported.source,
        "x[^1]\n\n[^3]: [^m]{role=one}\n\n[^1]: [^m]{role=two}\n\n[^m]: note\n"
    );
}

#[test]
fn indented_definition_with_shared_call_keeps_source_roles() {
    let input = "[^a]: [^m]{role=one}\n\n  [^a %% b]: [^m]{role=two}\n\n[^m]: note\n";
    let imported = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    assert_eq!(
        imported.source,
        "[^1]: [^m]{role=one}\n\n[^a]: [^m]{role=two}\n\n[^m]: note\n"
    );
}
