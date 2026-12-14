use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn encoded_and_escaped_pipe_note_labels_stay_distinct() {
    let first = "[^A|B]: Note.\n\n| T[^a\\|b] |\n|---|\n";
    let source = Carve::new()
        .import_document(first, &ImportOptions::new(ImportFormat::Gfm))
        .unwrap()
        .source;
    assert_eq!(source, "|= T[^A%7CB] |\n\n[^A%7CB]: Note.\n");
    let input = "[^a%7Cb]: Z.\n\n[^a|b]: Note.\n\n| T[^a\\|b] [^a%7cb] |\n|---|\n";
    let source = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
        .unwrap()
        .source;
    assert_eq!(
        source,
        "|= T[^a\\|b] [^a%7Cb] |\n\n[^a%7Cb]: Z.\n\n[^a\\|b]: Note.\n"
    );
}

#[test]
fn a_bare_pipe_reference_outside_the_table_survives_the_rewrite() {
    let input = "[^a%7Cb]: Z.\n\n[^a|b]: Note.\n\nOutside[^a|b]\n\n| T[^a\\|b] [^a%7cb] |\n|---|\n";
    let source = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
        .unwrap()
        .source;
    assert!(source.contains("Outside[^a\\|b]"), "{source}");
}
