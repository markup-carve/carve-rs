use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn escaped_bracket_repeated_note_label_imports() {
    let input = "[^a\\]b]\n\n[^a\\]b]: [^a\\]b]: x\n";
    let actual = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
        .expect("GFM import succeeds")
        .source;
    assert_eq!(actual, "[^a\\]b]\n\n[^a\\]b]: x\n");
}

#[test]
fn escaped_bracket_labels_keep_one_thousand_repeated_bodies() {
    let carve = Carve::new();
    for left in ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"] {
        for right in ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"] {
            for body in [
                "x", "y", "z", "one", "two", "three", "red", "blue", "left", "right",
            ] {
                let label = format!("{left}\\]{right}");
                let input = format!("[^{label}]\n\n[^{label}]: [^{label}]: {body}\n");
                let expected = format!("[^{label}]\n\n[^{label}]: {body}\n");
                let actual = carve
                    .import_document(&input, &ImportOptions::new(ImportFormat::Gfm))
                    .expect("GFM import succeeds")
                    .source;
                assert_eq!(actual, expected, "input: {input}");
            }
        }
    }
}
