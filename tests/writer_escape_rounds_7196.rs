//! C2-W-088, C2-W-133: alternating reference repair chains finish with the same source and losses.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

#[test]
fn djot_reference_lines_keep_their_repair_result() {
    let carve = Carve::new();
    for lines in [400, 800] {
        let source = "[a [a][][x]: /u\n".repeat(lines);
        let imported = carve
            .import_from(
                &source,
                ImportFormat::Djot,
                &ImportOptions::default(),
                &LossOptions::default(),
            )
            .unwrap();
        assert_eq!(imported.source.lines().count(), lines);
        assert!(imported.source.starts_with("\\[a [a][][x]: /u\n"));
        assert_eq!(
            imported
                .diagnostics
                .iter()
                .filter(|entry| entry.code == "structure-unspellable")
                .count(),
            100
        );
    }
}
