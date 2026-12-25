use carve::api::{Carve, ImportFormat, ImportOptions};

fn notes(units: usize, letter: &str) -> (bool, String) {
    let label = letter.repeat(units / letter.encode_utf16().count());
    let input = format!("a[^{label}]\n\n[^{label}]: note\n");
    let source = Carve::new()
        .import_document(&input, &ImportOptions::new(ImportFormat::Gfm))
        .expect("GFM import succeeds")
        .source;
    let is_note = !source.contains("\\[^");
    (is_note, source)
}

/// micromark counts at most 999 UTF-16 units in a note label.
#[test]
fn a_note_label_over_the_limit_is_text() {
    for (units, letter, expected) in [
        (999, "b", true),
        (1000, "b", false),
        (998, "\u{1F600}", true),
        (1000, "\u{1F600}", false),
    ] {
        let (is_note, source) = notes(units, letter);
        assert_eq!(is_note, expected, "{units}: {source}");
        assert!(!source.contains(|c: char| c.is_control() && c != '\n'));
    }
}

#[test]
fn only_a_definition_is_no_note_and_no_other_character_changes() {
    let label = "b".repeat(1000);
    let input = format!("[link](/[^{label}]:)\n\n&#1;\n\n[^{label}]: note\n");
    let source = Carve::new()
        .import_document(&input, &ImportOptions::new(ImportFormat::Gfm))
        .expect("GFM import succeeds")
        .source;
    assert!(source.starts_with("[link](/[^bbb"), "{source}");
    assert_eq!(source.matches('\u{1}').count(), 1, "{source}");
}

#[test]
fn a_long_label_in_a_list_item_defines_nothing() {
    for (open, start) in [("\\[", "^b"), ("[", "b")] {
        let label = start.to_owned() + &"b".repeat(1000);
        let source = Carve::new()
            .import_document(
                &format!("- [{label}]: x\n"),
                &ImportOptions::new(ImportFormat::Gfm),
            )
            .expect("GFM import succeeds")
            .source;
        assert_eq!(source, format!("- {open}{label}]: x\n"));
    }
}
