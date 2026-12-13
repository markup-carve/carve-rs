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
fn escaped_bracket_in_unresolved_text_or_link_keeps_gfm_text_reading() {
    let carve = Carve::new();
    for (input, expected) in [
        ("[^a\\]b]\n", "\\[^a]b]\n"),
        (
            "foo [^a\\]b](http://x) bar\n",
            "foo [\\^a\\]b](http://x) bar\n",
        ),
        ("[x](url \"[^a\\]b\")\n", "[x](url \"[^a]b\")\n"),
    ] {
        let actual = carve
            .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
            .expect("GFM import succeeds")
            .source;
        assert_eq!(actual, expected);
    }
}

#[test]
fn uncalled_escaped_bracket_note_and_reparsed_called_note_keep_labels() {
    let carve = Carve::new();
    for (input, expected) in [
        ("[^a\\]b]: x\n", "[^a\\]b]: x\n"),
        (
            "[^a\\]b]\n\n[^a\\]b]: x\n\n[^z]: y\n",
            "[^a\\]b]\n\n[^a\\]b]: x\n\n[^z]: y\n",
        ),
    ] {
        let actual = carve
            .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
            .expect("GFM import succeeds")
            .source;
        assert_eq!(actual, expected);
    }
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
