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
