use carve::api::ImportOptions;

#[test]
fn html_text_diagnostic_ends_at_its_own_node() {
    let result =
        carve::api::import_document("<div> &amp;<p>after</p></div>", &ImportOptions::default())
            .unwrap();
    let entry = result
        .diagnostics
        .iter()
        .find(|e| e.code == "import-whitespace-normalized")
        .unwrap();
    assert_eq!(entry.foreign_type.as_deref(), Some("#text"));
    let range = entry.range.as_ref().unwrap();
    assert_eq!((range.start_offset, range.end_offset), (5, 11));
}

#[test]
fn decoded_angle_entity_has_its_own_source_range() {
    let result =
        carve::api::import_document("<div> &lt;<p>x</p></div>", &ImportOptions::default()).unwrap();
    let entry = result
        .diagnostics
        .iter()
        .find(|e| e.code == "import-whitespace-normalized")
        .unwrap();
    let range = entry.range.as_ref().unwrap();
    assert_eq!((range.start_offset, range.end_offset), (5, 10));
}

#[test]
fn multi_character_entity_stays_within_its_source_range() {
    let result =
        carve::api::import_document("<div> &fjlig;<p>x</p></div>", &ImportOptions::default())
            .unwrap();
    let entry = result
        .diagnostics
        .iter()
        .find(|e| e.code == "import-whitespace-normalized")
        .unwrap();
    let range = entry.range.as_ref().unwrap();
    assert_eq!((range.start_offset, range.end_offset), (5, 13));
}

#[test]
fn literal_angle_text_keeps_its_own_source_range() {
    for (input, expected_end) in [("<div> x<3</div>", 9), ("<div> &amp;<3</div>", 13)] {
        let result = carve::api::import_document(input, &ImportOptions::default()).unwrap();
        let entry = result
            .diagnostics
            .iter()
            .find(|e| e.code == "import-whitespace-normalized")
            .unwrap();
        let range = entry.range.as_ref().unwrap();
        assert_eq!((range.start_offset, range.end_offset), (5, expected_end));
    }
}
