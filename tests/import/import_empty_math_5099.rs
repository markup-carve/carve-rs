//! C2-M-069: a math node with no content has no Carve spelling.

use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn gfm_empty_dollar_math_does_not_refuse_import() {
    let imported = Carve::new()
        .import_document("a\n\n$$\n$$\n\nb\n", &{
            let mut value = ImportOptions::new(ImportFormat::Gfm);
            value.math = true;
            value
        })
        .expect("GFM import");
    assert_eq!(imported.source, "a\n\nb\n");
    assert!(
        imported
            .diagnostics
            .iter()
            .all(|d| d.channel == "import-assessment")
    );
}
