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
    let input = "[^a]: A [^m]{role=one}\n\n  [^a %% b]: B [^m]{role=two}\n\n[^m]: note\n";
    let imported = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    assert_eq!(
        imported.source,
        "[^1]: B [^m]{role=two}\n\n[^a]: A [^m]{role=one}\n\n[^m]: note\n"
    );
}

#[test]
fn flow_and_nested_definitions_keep_each_call_identity() {
    let input =
        "F[^m]{role=F}\n\n[^a %% b]: A [^m]{role=A}\n\n  [^b]: B [^m]{role=B}\n\n[^m]: note\n";
    let imported = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    assert_eq!(
        imported.source,
        "F[^m]{role=F}\n\n[^b]: B [^m]{role=B}\n\n[^3]: A [^m]{role=A}\n\n[^m]: note\n"
    );
}

#[test]
fn different_nested_call_labels_keep_their_attributes() {
    let input = "[^a %% b]: A [^m]{role=A}\n\n  [^a]: B [^n]{role=B}\n\n[^m]: note\n\n[^n]: note\n";
    let imported = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    assert_eq!(
        imported.source,
        "[^a]: B [^n]{role=B}\n\n[^3]: A [^m]{role=A}\n\n[^m]: note\n\n[^n]: note\n"
    );
}

#[test]
fn authored_attribute_with_marker_name_survives() {
    let input = "- [^n]: [^m]{data-carve-note-call=auth role=inside}\n- after[^m]{role=outside}\n\n[^m]: note\n";
    let imported = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    assert!(imported.source.contains("data-carve-note-call=auth"));
    assert!(imported.source.contains("role=inside"));
    assert!(imported.source.contains("role=outside"));
    assert!(imported.diagnostics.is_empty());
}

#[test]
fn terminal_note_marker_cannot_match_an_authored_value() {
    let input = "x[^n]{data-carve-note-call=8 role=flow}\n\n[^n]: [^m]{role=inside}\n";
    let imported = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    assert_eq!(
        imported.source,
        "x[^n]{data-carve-note-call=8 role=flow}\n\n[^n]: [^m]{role=inside}\n\n[^m]: %%\n"
    );
}

#[test]
fn note_identity_survives_a_space_marker_collision() {
    let occupied = (0xE000..=0xE0FF)
        .map(|code| char::from_u32(code).expect("private-use scalar"))
        .collect::<String>();
    let input = format!(
        "{{% QZJX{occupied} %}}\n\n[^a]: A [^m]{{role=one}}\n\n  [^a %% b]: B [^m]{{role=two}}\n\n[^m]: note\n"
    );
    let imported = Carve::new()
        .import_document(&input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    assert!(imported.source.contains("[^m]{role=one}"));
    assert!(imported.source.contains("[^m]{role=two}"));
    assert!(!imported.source.contains("data-carve-note-call"));
}

#[test]
fn uppercase_authored_marker_name_does_not_displace_call_identity() {
    let input = "[^a]: [^m]{role=one} [^m]{DATA-CARVE-NOTE-CALL=auth role=two}\n\n[^m]: note\n";
    let imported = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    assert_eq!(
        imported.source,
        "[^a]: [^m]{role=one} [^m]{role=two data-carve-note-call=auth}\n\n[^m]: note\n"
    );
}

#[test]
fn lowercase_authored_marker_name_does_not_displace_call_identity() {
    let input = "[^a]: [^m]{role=one} [^m]{data-carve-note-call=auth role=two}\n\n[^m]: note\n";
    let imported = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    assert_eq!(
        imported.source,
        "[^a]: [^m]{role=one} [^m]{data-carve-note-call=auth role=two}\n\n[^m]: note\n"
    );
}

#[test]
fn marker_only_call_does_not_report_an_empty_attributes_loss() {
    let input = "[^b]: A [^a] B [^b]{role=B}\n";
    let imported = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    assert!(
        imported.diagnostics.is_empty(),
        "{:?}",
        imported.diagnostics
    );
}

#[test]
fn case_folded_authored_marker_names_keep_the_first_value_once() {
    let input = "[^m]{DATA-CARVE-NOTE-CALL=upper data-carve-note-call=lower}\n\n[^m]: note\n";
    let imported = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    assert_eq!(
        imported.source,
        "[^m]{data-carve-note-call=upper}\n\n[^m]: note\n"
    );
    assert!(imported.diagnostics.is_empty());
}
