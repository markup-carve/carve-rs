//! C2-M-069: a math node with no content has no Carve spelling.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

#[test]
fn gfm_empty_dollar_math_does_not_refuse_import() {
    let imported = Carve::new()
        .import_from(
            "a\n\n$$\n$$\n\nb\n",
            ImportFormat::Gfm,
            &{
                let mut value = ImportOptions::default();
                value.math = true;
                value
            },
            &LossOptions::default(),
        )
        .expect("GFM import");
    assert_eq!(imported.source, "a\n\nb\n");
    assert!(
        imported
            .diagnostics
            .iter()
            .all(|d| d.channel == "import-assessment")
    );
}
