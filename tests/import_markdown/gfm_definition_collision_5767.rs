//! Distinct GFM labels can decode to the same Carve reference key.

use carve::api::{self, ImportFormat, ImportOptions};

fn imported(input: &str) -> String {
    api::import_document(input, &ImportOptions::new(ImportFormat::Gfm))
        .expect("GFM import")
        .source
}

#[test]
fn a_later_authored_label_with_the_same_carve_key_stays_inline() {
    assert_eq!(
        imported("[a\\|b]: /e\n[a&#124;b]: /f\n\nsee [a&#124;b] and [a\\|b]\n"),
        "see [a|b](/f) and [a|b]\n\n[a|b]: /e\n"
    );
}

#[test]
fn a_first_label_with_an_escaped_destination_remains_a_reference() {
    assert_eq!(
        imported("[a\\|b]: /\\&amp;\n[a&#124;b]: /other\n\n[a\\|b] and [a&#124;b]\n"),
        "[a|b] and [a|b](/other)\n\n[a|b]: /&amp;\n"
    );
}

#[test]
fn equal_destinations_with_different_titles_stay_distinct() {
    assert_eq!(
        imported("[a\\|b]: /e \"one\"\n[a&#124;b]: /e \"two\"\n\n[a&#124;b] and [a\\|b]\n"),
        "[a|b](/e \"two\") and [a|b]\n\n[a|b]: /e \"one\"\n"
    );
}
