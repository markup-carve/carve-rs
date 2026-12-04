//! carve#7142: GFM import keeps footnote definitions in source order. Expected
//! values are carve-js cffbe3f3 (`gfm-note-order-7142.test.ts`), which match
//! carve-js 0.1.17 `markdownToCarve(input, 'gfm')`.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

const CASES: &[(&str, &str)] = &[
    (
        "t[^b] [^a]\n\n[^a]: one\n\n[^b]: two\n",
        "t[^b] [^a]\n\n[^a]: one\n\n[^b]: two\n",
    ),
    (
        "t[^b]\n\n[^a]: one\n\n[^b]: two\n",
        "t[^b]\n\n[^a]: one\n\n[^b]: two\n",
    ),
    (
        "t[^a] [^b]\n\n[^b]: one\n\n[^a]: two\n\n[^b]: three\n",
        "t[^a] [^b]\n\n[^b]: one\n\n[^a]: two\n",
    ),
    (
        "[^b]: B\n\nt[^a] [^b]\n\n[^a]: A\n\nend\n",
        "t[^a] [^b]\n\nend\n\n[^b]: B\n\n[^a]: A\n",
    ),
    (
        "t[^2] [^1] [^10]\n\n[^10]: x\n\n[^1]: one\n\n[^2]: two\n",
        "t[^2] [^1] [^10]\n\n[^10]: x\n\n[^1]: one\n\n[^2]: two\n",
    ),
    (
        "| h |\n|---|\n| c[^z] [^a] |\n\n[^z]: Z\n\n[^a]: A\n",
        "|= h |\n| c[^z] [^a] |\n\n[^z]: Z\n\n[^a]: A\n",
    ),
    (
        "t[^b] [^a]\n\n- x\n\n  [^b]: two\n\n[^a]: one\n",
        "t[^b] [^a]\n\n- x\n\n[^b]: two\n\n[^a]: one\n",
    ),
];

#[test]
fn gfm_note_definitions_keep_source_order() {
    for &(input, expected) in CASES {
        let imported = Carve::new()
            .import_from(
                input,
                ImportFormat::Gfm,
                &ImportOptions::default(),
                &LossOptions::default(),
            )
            .expect("GFM import");
        assert_eq!(imported.source, expected, "{input:?}");
    }
}
